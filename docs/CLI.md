# Portcove CLI

Use the standalone CLI to inspect and manage one library. Choose the library
before you run commands that open it. This guide describes the current source.
The published Alpha 2 CLI uses API 34. Later versions add library identity,
reviewed first installs, stored launch requests, and the activity feed.
Check the capabilities of the [published package](DOWNLOADS.md) you choose.
If you develop an integration against current source, choose an
[identified compatible build](INTEGRATION-AUTHOR.md#choose-a-cli-and-fixture-library).

## Task guides

| Task                                                | Route                                                                                                                                                         |
| --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Browse, register game files, install and play       | [Using the CLI](#using-the-cli)                                                                                                                               |
| Explore all projects and finish upstream setup      | [Download and finish setup](#download-and-finish-setup)                                                                                                       |
| Choose the library and inspect its identity         | [Library selection](#library-selection) and [identity](#library-identity)                                                                                     |
| Inspect, find or relink original files              | [Game-file tasks](#find-and-relink-game-files)                                                                                                                |
| Check releases, manage updates and inspect outcomes | [Automation and game management](#idempotent-automation)                                                                                                      |
| Move games from GitHub Launcher or Quiver           | [Move from another launcher](#move-from-another-launcher)                                                                                                     |
| Keep an exact local build for a stable setup        | [Retained builds and setup references](#retained-builds-and-setup-references)                                                                                 |
| Export metadata and restore copied library content  | [Export and restore](#export-and-restore-a-library)                                                                                                           |
| Continue a qualified game's saves on another device | [Portable saves](#portable-saves) and the optional [save folder](#save-folder-transport)                                                                      |
| Move a library or recover a transfer                | [Move](#move-a-library) and [interrupted transfers](#recover-an-interrupted-transfer)                                                                         |
| Request cancellation and establish the outcome      | [Cancel work safely](#cancel-work-safely)                                                                                                                     |
| Resolve disc-tool prerequisites or GitHub access    | [Disc tools](#disc-formats-and-optional-tools) and [authentication](#github-authentication)                                                                   |
| Build a machine consumer                            | [JSON/JSONL reference](#automation-and-integration-reference), [author workflow](INTEGRATION-AUTHOR.md) and [schema history](reference/cli-schema-history.md) |

The [glossary](../GLOSSARY.md) defines domain objects; the
[content-design contract](CONTENT-DESIGN.md) defines human wording. Neither
changes command names, serialized fields, IDs, timestamps or permission checks.

## Using the CLI

Run `portcove --help` for four task groups: **Everyday commands**, **Game files
and library**, **Updates and recovery**, and **Advanced and integration**.
Before you run a command that changes data, run `portcove COMMAND --help`.
Read its arguments, required review inputs, and examples. For software clients,
use capabilities, schemas, and JSON/JSONL for stable responses.

Get `PORT_ID` from `catalog list`. For source commands, run
`portcove catalog show PORT_ID`. If it shows a `Game-file profile ID` or
`BIOS profile ID`, use the applicable one as `PROFILE_ID`. Substitute paths on
your machine. If you use a library other than the saved default, pass
`--library PATH`. For scripts, use the
[automation reference](#automation-and-integration-reference).

1. Browse the full descriptive directory with `portcove catalog listings`.
   For managed definitions, use `portcove catalog list`, then read a port's game
   file and BIOS requirements with `portcove catalog show PORT_ID`. Use
   `portcove plan PORT_ID` to review what an installation would do. Listing
   visibility alone does not offer managed installation or establish support.
2. If that port needs your game files, save the required file location with
   `portcove source add PROFILE_ID PATH`. Portcove checks the expected file and
   saves its location; it does not copy, move, or upload it. Use
   `portcove source list` to check saved locations.
3. Run `portcove install PORT_ID` after reviewing the plan. Installation can
   download and activate a managed version, subject to its source and host
   requirements. Use [reviewed first installation](#reviewed-first-installation)
   when the caller needs to bind execution to the exact separately reviewed plan. `portcove status PORT_ID` reports the resulting state. To reuse
   the current install when its required runtime is present, or install a
   selected release, run `portcove ensure PORT_ID`. Check reported launch blockers
   with `portcove status PORT_ID` separately.
4. Start the installed game with `portcove exec PORT_ID`. Portcove supervises
   the process and retains a launch activity; inspect recent outcomes with
   `portcove activity`. Review reported launch blockers first in
   `portcove status PORT_ID`.
5. Check for an update with `portcove check PORT_ID`. To follow the port's saved
   update policy, use `portcove reconcile PORT_ID`; a notify policy can report
   an available update without installing it. Review the current channel and
   policy in `portcove status PORT_ID` before changing anything.
6. For managed saved data, run `portcove backup create PORT_ID`, then
   `portcove backup list PORT_ID` to inspect verified backups and any problems.
   A backup is not a copy of the game files. Review backup and restore
   consequences in `portcove backup --help` before deleting or restoring one.

After a managed version switch, `portcove status PORT_ID` includes the recorded
file-preservation outcome when its target is still active. It distinguishes
copied files, unchanged copies removed from the target, differing copies kept
separately, unreadable files and files supplied by the new package. Complete
counts and measured copy/space bytes are separate from bounded path examples;
older records may lack those totals. This is a historical result, not a fresh
file check or a new failure. An earlier version's missing recorded folder is
reported without inventing its location. JSON exposes the same optional
`carried_files` read model; malformed or future-format disclosure is omitted
without breaking the rest of status. It grants no additional file operation.

Human `backup delete` and `backup restore` show the selected archive folder,
exact content and review hashes, UTC creation time, file count and size before
confirmation. The review distinguishes current managed saved data from Core's
safety-backup decision: an existing empty saved-data folder does not imply a
safety backup will be created. Deletion preserves live saved data and other
backups; restoration preserves the selected backup and reports whether a safety
backup is planned before replacement. Declining leaves the reviewed data intact.
`--yes` supplies confirmation but still shows the human review; `--json` and
`--jsonl` retain their existing output without that document. Core rechecks the
reviewed contents when executing the authorized action.

For a port offering **Use an existing installation**, choose its native executable
and working directory explicitly. For example, review
`portcove external select-preview render96ex C:/Games/Render96/sm64.us.f3dex2e.exe --working-directory C:/Games/Render96 --arg=--savepath --arg=!`.
Repeat the same details with `external select`, its `--expected-preview` and
`--yes` to confirm execution intent. Use `--arg=VALUE` once per documented
argument. A runtime that uses fixed launch arguments can refuse additional
arguments on `exec`. For a user-selected executable, review and save the
new arguments with `external select-relink-preview` and `external select-relink`.
`portcove exec render96ex` launches the saved selection.
`external remove render96ex` removes Portcove's reference and preserves every
external file. You or the selected upstream launcher manage setup and updates. Selected
bytes are not certified as an authenticated official package, and this route
offers no managed backup, repair, update, rollback or file deletion. A descriptive
catalog listing is sufficient; a managed definition or declared platform is not
required for this explicit alternative. Script launchers and library-owned paths
are refused; use a supported native executable or native upstream launcher.

### Download and finish setup

`portcove catalog listings` returns the complete descriptive directory, including
projects without managed definitions. `catalog list`, `catalog show` and
`catalog export` inspect the narrower strict operational definitions. Contributors
edit [per-ID records](CATALOG.md#adding-or-changing-a-port); the descriptive
`listings.json` and strict `catalog.json` aggregates are generated outputs. Unknown platform or package facts in a listing
do not establish support. Desktop uses the same directory and lets the
player reset catalog filters with **All ports**.

For a GitHub-hosted upstream project:

```sh
portcove setup candidates PORT_ID
portcove setup candidates PORT_ID --release-id RELEASE_ID
portcove setup candidates PORT_ID --channel beta
portcove setup candidates PORT_ID --release-window 60
portcove setup preview PORT_ID --release-id RELEASE_ID --asset-id ASSET_ID --destination-parent C:/Games --extract
portcove setup download PORT_ID --release-id RELEASE_ID --asset-id ASSET_ID --destination-parent C:/Games --extract --expected-preview PREVIEW_SHA256 --yes
portcove setup pending
portcove setup targets PORT_ID --pending-id RECORD_ID
```

Choose IDs returned by `setup candidates`; Core selects a release by channel and
assesses its packages for this host. The response includes the selected release,
recommendation, reasons, alternatives, coverage and a read-only default download
parent. Explicit release inspection does not require complete older history.
The release list shows the newest 10 releases by default; `--release-window`
lists up to 1,000 so an older release can be chosen (Desktop's **Show older
releases** widens it in steps of 25). A selected GitHub release's asset inventory
is read in full, up to GitHub's 1,000-asset limit per release.
Review the actual package name, source, size, checksum evidence
and new destination. It does not infer that every upstream asset is a playable
package for this computer. Omit `--extract` for an installer or unsupported
archive that the player will handle using upstream instructions. Acquisition
does not run an installer. `setup targets` inspects a completed download for
bounded native launch suggestions without executing files. Registration remains
explicit and may select an executable outside the download folder after upstream
setup; retain its working directory and literal arguments.

With no maintained executable hints, an extracted package can suggest a program
through its root `recomplauncher.json`. Core reads format 1 and takes the first
exact `start.program` path that matches an inspected native candidate. If the
manifest declares `repo`, it must agree with the selected GitHub project. For a
listing bound to a numeric repository ID, the verified release route can identify
the same project after a rename. If the declaration is unavailable or has no usable
match, ordinary suggestions remain available. The choice still needs confirmation. Portcove does not use its
arguments, environment, setup commands, or loader declarations.

GitLab listings use the same candidates, preview, download and pending workflow.
Use the exact provider-qualified references returned by candidates:

```sh
portcove setup candidates PORT_ID --gitlab-project-id PROJECT_ID --release-tag TAG
portcove setup preview PORT_ID --gitlab-project-id PROJECT_ID --release-tag TAG --gitlab-link-id LINK_ID --gitlab-file-id FILE_ID --destination-parent C:/Games --extract
portcove setup download PORT_ID --gitlab-project-id PROJECT_ID --release-tag TAG --gitlab-link-id LINK_ID --gitlab-file-id FILE_ID --destination-parent C:/Games --extract --expected-preview PREVIEW_SHA256 --yes
```

GitLab acquisition requires a same-project registry file with independently
published size and SHA-256. External file hosts, upload links and missing registry
joins remain explicit limitations, even when upstream publishes other files.
A reuploaded registry file requires a new selection and review. GitLab tags and
links are never numeric GitHub release or asset IDs. Pending records retain the
original listing and explicit provider identity; unsupported record formats are
refused before recovery or mutation. Downloading a patcher or installer does not
complete its upstream setup or establish a playable installation.

Core re-reads the selected release/asset and binds the review to the destination.
A supplied checksum must match. Without an upstream checksum the observed
download hash is recorded with that limitation. Generic setup download supports
bounded ZIP, tar.gz, tar.xz and 7z extraction under the existing traversal, link,
collision and expansion limits. TAR.XZ accepts one unpadded stream of plain
LZMA2 blocks with CRC32 or CRC64. The 7z route accepts its supported codecs.
Corruption, unsupported framing or cancellation stops extraction before a
completed setup is published. Managed installation uses its own archive rules.
See [Core's acquisition and extraction boundary](ARCHITECTURE.md#discovery-listings-and-user-owned-setup).
Publication creates a fresh child folder outside the entire Library root and managed output
locations, with atomic refusal to replace an existing destination.

The downloaded folder becomes user-owned. Its durable **Downloaded—finish setup**
record appears in Library after restart, with **Continue setup** and **Open
folder**. Complete the upstream steps, then use `external select-preview` and
`external select` with the chosen native executable, directory and literal
arguments. The exact matching setup record is retired with registration;
download provenance does not certify the resulting executable or game data.
An interrupted handoff is reconciled from the recorded attempt and publication
receipt. An unresolved attempt remains visible as requiring attention.

`setup pending` reports each finished download's setup stage in `progress`.
A new download is `artifact-obtained`. Desktop's **Open folder** and setup
guide record `upstream-setup-opened`. `external select-preview` checks the
chosen program and records `final-selected`. `external select` records
`registration-reviewed` before it registers the game. Human output adds Core's
explanation, any notice and the next step. The stage survives a restart.
Registration rechecks the kept package against its SHA-256 and does not
download it again. If the listed source, the catalog definition for this
setup, a download restriction, the package's role or the kept package
changes, the stage becomes `invalidated` with a typed `kind` and a next step.
Forget that setup to start again; your files stay in place. A newer upstream
version is only a notice: you can still add the game you set up.

`setup forget PORT_ID --pending-id RECORD_ID` forgets only that exact setup
record. It does not remove handed-off files. Each port has one active managed
installation or external registration. A separate downloaded setup may coexist
with an external registration until a reviewed change replaces its launch target.

If a public GitHub port is missing from Discover, use **Add games → Use an
existing installation → Add a port missing from Discover**. Enter the project's
main GitHub address and choose the executable you already set up. Review the
start folder and confirm the registration. The equivalent CLI commands are
`external select-project-preview PROJECT_URL EXECUTABLE --working-directory FOLDER`
and `external select-project PROJECT_URL EXECUTABLE --working-directory FOLDER --expected-preview SHA256 --yes`.
Pass one `--arg` per launch option to both commands when needed.

Portcove sends just the project address to GitHub to verify its public
repository ID. It keeps your launch details in this library. If the signed
catalog later adds that exact repository identity, the existing library entry
picks up its catalog details without moving files or changing its launch
settings. If a catalog entry already names the project, select it in Discover.

When an upstream update changes the executable or working directory, use
`external select-relink-preview PORT_ID EXECUTABLE --working-directory DIRECTORY`
and `external select-relink` with the matching `--expected-preview` and `--yes`.
Use `--arg=VALUE` for every reviewed argument. The registration identity and old
external files remain intact. The player or upstream launcher remains the
runtime-replacement owner.

For a fitting native-portable definition, `external managed-preview PORT_ID`
reviews a separate managed runtime while the current external copy stays usable.
`external change-to-managed PORT_ID --expected-preview SHA256 --yes` prepares and
verifies that copy, then atomically switches the saved route. Pass the same
optional `--channel` and `--output-directory` in both commands. The destination
must be separate from the external folder. No external file or save is adopted,
copied or deleted; the new runtime may still read its existing upstream profile
on a later explicit Play. Keep a separate backup of that profile. Core retains
the update policy and rechecks consent, registration, definition, release and
destination. A pre-existing Core data store, shared-account contract, unfinished
download or richer setup requiring an unsupported transition remains held with
the current registration preserved; inspect the offered reason before proceeding.

For an eligible managed portable definition, use the ordinary `plan`, `install`,
`check`, `update`, `activate`, `rollback` and `policy` commands. Portcove owns
runtime replacement through the same lifecycle as deeper integrations. Upstream
first-launch setup can remain responsible for original-file selection. Declared
player data follows the retained persistence contract; outside data remains
outside managed backups. Removing a setup reminder or external registration never
transfers managed replacement/removal rights.

`catalog inspect-listings --path FILE` validates an inert versioned listing
projection before opening a Library. Validation neither installs an integration
nor signs, accepts or publishes that file. Machine consumers negotiate
`catalog.listings`, `setup.*` and `external.select-relink` through capabilities and
use the exported DTOs; these additions do not relax `PortDefinition`.
An optional `--format-version N` exports that exact validated input through Core’s
existing compatibility projection, without opening a library. The default keeps
the input’s format; unsupported exports are refused.

### Exact-package registration

An official port that offers an exact-package user-prepared runtime uses a separate route:
prepare the exact accepted package outside Portcove, run `portcove external
preview PORT_ID PATH` against its extracted folder, then `portcove external
register PORT_ID PATH` to review and save a non-owning reference. `portcove exec
PORT_ID` supervises its launch. `portcove external remove PORT_ID` removes only
that reference; it never uninstalls or cleans up external files. The catalog must
actually offer this route for the selected platform. Portcove checks immutable
package files at registration and launch; game-owned output remains outside
Portcove backup and restore. Source files, when required, are registered
separately through the accepted source profile.

Wave Race 64: Recompiled offered this route on Windows until November 13, 2026;
its catalog now installs the same v1.0.2 package through `portcove install`,
and Core creates its `portable.txt`. A copy registered earlier keeps its
retained exact-tree contract, including the player-created empty `portable.txt`
beside `WaveRace64Recomp.exe`, and continues to launch in place. Portcove does
not back up, remove, or restore that copy's files.

Human results lead with the task and its actual outcome, followed by relevant
review fingerprints, retained locations and the next supported action. Ports
and game-file profiles use display names with their operational IDs when the
catalog supplies a name; a missing name does not create a new identity. Batch
summaries count successful items separately from items that did not succeed,
while retaining each failure or cancellation outcome. Byte quantities use IEC
units, such as KiB and MiB, while unknown observations stay explicit.

Timestamps are labeled by meaning, such as Created, Started, Finished, Expires
or Resets, and include an explicit offset (`Z` denotes UTC). A value outside
the supported timestamp range is labeled unknown. Review fingerprints,
consequential file hashes and publisher keys remain complete. `--json` and
`--jsonl` retain their original IDs, byte counts and timestamp fields.

## Review and change game settings

For an active managed Windows x86-64 installation, `game-settings list PORT_ID`
reports settings admitted by that installation's exact retained release contract.
Unsupported versions remain usable through their independently assessed basic
setup and launch path; a current catalog setting cannot grant an older install
new write access.

```text
portcove game-settings list PORT_ID
portcove game-settings review PORT_ID FILE_ID SETTING_ID --value 70
portcove game-settings apply PORT_ID FILE_ID SETTING_ID --value 70 --expected-review REVIEW_SHA256
```

Use the file and setting IDs returned by `list`. `--value` is one JSON boolean,
number or quoted enum scalar. Use `--reset` instead of `--value` in both review
and apply to set only that key to its retained declared default. Apply requires
the exact review SHA-256; changed installation, configuration or physical file
identity requires a fresh review. It does not silently regenerate consent.
Unrelated keys and supported INI comments remain intact. Close the game before
editing; conflicting writers or uncertain interrupted custody refuse edits and
retain recovery evidence.

In Desktop, open the managed game's **Game settings** tab and choose
**Read game settings**. Edit the values or choose **Use default**. Choose
**Review changes** for that file, then **Save changes** to confirm the full
review. Each review covers one file and up to 16 declared settings. The game
workspace's **Review changes** disclosure shows pending settings files and Mods
together. Choose a file or Mods to open its own review. Each confirmation
applies only the scope it shows. A materialized setup binds the settings review
to its installed version and revision.
If the setup or file changes, read the settings again and check your draft
before proceeding. Reading and reviewing leave the game files untouched.
Persisted bytes and fixtures do not establish actual game consumption. The
owning qualification records that separately for each declared release.

## Path rules

Portcove requires every path that crosses a durable SQLite/JSON boundary or child-process argument/environment boundary to be valid Unicode. On Unix, a non-UTF-8 library, source, install, backup, lifecycle, executable, or generated runtime path fails with `unsupported` instead of being stored or launched through a lossy alias.

Quote paths containing spaces when typing in a shell. Programs should pass
separate arguments with shell execution disabled, as shown in the
[author guide](INTEGRATION-AUTHOR.md#discover-and-bind). Unicode support does not
remove a source profile's format rules, archive/transfer path checks or a
retained upstream runtime's narrower path policy. In particular, whole-library
moves retain their documented portable filename policy; they do not rename or
normalize original game-file references.

## Release channels

Game-port release channels display as **Stable / Preview / Rolling**. Current game-port CLI inputs prefer `stable` / `preview` / `rolling`; `beta` remains a compatibility alias for `preview`. Both Preview spellings select the same existing stream. Canonical JSON, catalog, installation and preference values remain `stable` / `beta` / `rolling`; no serialized `preview` value or saved-choice migration is introduced. Copied commands and integrations may retain `beta` when the intended CLI's Preview input support is unverified, preserving supported older consumers. Changing the spelling does not select a different release. Offered channels, the selected stream and the actual upstream release are separate facts. Installs, game updates and catalog download offers on Preview take the newer of the latest eligible prerelease and the latest eligible stable release; when their versions cannot be compared, the one the project lists first (#9702). A newer stable release is offered above an older prerelease, and a stable hotfix on an older line does not replace a newer prerelease. A stable release offered on Preview does not acquire an upstream Beta/Alpha designation. Original upstream tags/names, application Public beta milestones, qualification evidence and compatibility limitations retain their own meaning.

Use `portcove plan PORT_ID --channel preview`, `portcove install PORT_ID --channel preview`,
`portcove ensure PORT_ID --channel preview`, or `portcove channel set PORT_ID preview`.
The legacy `beta` spelling remains accepted on each route. Inputs remain case-sensitive;
Stable/Rolling spellings, omitted-channel defaults, consent and eligibility checks are unchanged.
Changing a saved channel does not install or activate a release.

Use `portcove channel review-exact PORT_ID TAG` to review an exact release in the
current channel and platform. Confirm the displayed package with
`portcove channel pin PORT_ID TAG --review-sha256 SHA256`. The confirmation
rechecks the exact provider identity and library preference. Future plans,
installs, checks, and maintenance use that exact package. When the provider
removes or changes it, the operation reports the refusal for that pin.
A check can also report the channel's current candidate as information.

Use `portcove channel follow PORT_ID` to clear the exact choice. Switching to
another channel also clears it, whether you choose the channel or activate a
version from another channel. A pin Core cannot read, or one saved for another
channel, pauses checks and installs for that game only; `portcove status`
reports it and `portcove channel follow PORT_ID` clears it. A command that names
a different `--channel` while a pin is saved asks you to follow the channel
first. Direct manifests can only select the current
catalog pin. Curated definitions require the separately admitted acquisition
route. A saved release preference establishes an intended package. Save and
configuration compatibility still depend on the installed game and its
reviewed data policy.

## Automation and integration reference

Use the [schema history](reference/cli-schema-history.md) for each affected
document and compatibility change. Current task sections retain operation
preconditions and recovery; a historical API number does not imply a published
package or authorize an operation.

Without a machine-output flag, reads and mutations use task-specific human
summaries or tables. Installation, updates, adoption, source changes, backups,
library transfers and catalog changes describe the returned outcome rather than
printing a generic field tree. Full documents remain available through
JSON/JSONL and explicit export commands. `portcove about` prints the product,
version, description, repository and license without opening a library.
Repeated operational commands do not print banners or artwork.

Human operation progress goes to standard error. An interactive terminal receives an updating inline byte counter. When standard error is redirected, Portcove emits a bounded line for each phase start and its final observed byte count instead of carriage-return updates for every chunk. A partial final count does not imply success; read the command result or retained activity for the authoritative outcome. Machine clients should use `--jsonl` for the full versioned event stream.
Schema-3 progress events can additionally supply stable `phase_id` and explicit
`unit` (`bytes`, `items`, `ports`, `indeterminate`). Both human adapters use these
producer facts. Older events without units display generic counts; display text
never establishes a unit or terminal success.

`--json` and `--jsonl` remain the stable automation surfaces and are byte-shape independent from human rendering. Use `--json catalog export` and `--json schema export` when consuming their full documents programmatically.

Human `status` keeps managed active/staged versions separate from the registered
external version, labeled user-owned. Both `status PORT_ID` and all-port `status`
group core action assessments by operational port ID and explain their existing
availability and reason codes, including game-file versus BIOS prerequisites and
definition holds. Ports without recorded assessments have no invented action
group. These read-only explanations do not authorize an operation or establish
complete runtime verification, native qualification or gameplay; execution
rechecks its own current inputs and consent. JSON/JSONL contracts are unchanged.

`schema export --contract input` describes values accepted by Rust deserialization,
including omitted fields with defaults. `schema export --contract output`
describes serialized values, including required emitted fields, nullable values
and fields omitted by serialization rules. The default remains `input` for
compatibility. Both modes export the same named schema inventory through
`schema.export`, and neither opens a library. Use the output contract when
checking response consumers; an input default does not mean an output field
will be absent. These are JSON shape contracts, not operation authorization or
validation of filesystem/network state.

The public CLI is the supported boundary for external frontends; the desktop is
not required to run it. [External frontend integration](INTEGRATIONS.md) defines
the launch-only, library, and lifecycle capability vocabulary, maintenance and
support-record expectations, author path, and Steam/Steam Deck boundaries. This
file documents current implemented behavior. Completed
[#30](https://github.com/boburning/portcove/issues/30) records the bounded public
surface audit and [#243](https://github.com/boburning/portcove/issues/243) the
reference-client proof. Their retained checklists do not reopen completed work.
Later consumer gaps require evidence and a current owner; a roadmap statement
does not ship a command or extend compatibility.

The Public beta contract keeps launch-only, library, and lifecycle consumers
independently useful: a basic launcher negotiates only the operations, formats,
schemas, and consequential semantics it uses rather than implementing every
management command. The completed audit covered stable identity,
metadata/artwork references, installation and readiness, requirements, allowed
next actions, stable blocked reasons, update eligibility, operation results, and
launcher-ready program, argument-array, working-directory, and explicit-library
information. Its recorded scope does not qualify the complete Playnite product,
automatic Steam entry management, or a later agent consumer.

That audit also covered verified runtime/library binding, operation-specific and
mixed-version compatibility, batch-read reuse, bounded polling/concurrency,
cancellation, prepared offline behavior, and measured refresh/launch
responsiveness. Budgets follow representative measurements rather than planning
claims. Runtime discovery must not blindly execute an untrusted candidate, and
no gap by itself authorizes a daemon, hidden cache authority, private API, or
standalone CLI self-updater. The implemented behavior below remains authoritative
until an exact reviewed change addresses a demonstrated consumer gap. See the
[public author path](INTEGRATION-AUTHOR.md) for current invocation and recovery
semantics; process-local authorization is not a persistent automation grant.

Future eligibility/evidence and independent-definition work must use one core
assessment across CLI, Tauri and integrations. Operation availability and reasons,
publisher origin/trust, digest provenance, source compatibility and scoped test
evidence must not collapse into one supported flag. Missing gameplay is not a
source mismatch. Observable schema changes require explicit versioning and
legacy/unknown-value handling; this planning contract adds no command or field.

The CLI API schema version is independent of the Portcove release version.

`port-capabilities PORT_ID` returns a format-1 read-only feature report for a
current or retained listing. `port-capabilities-batch --port PORT_ID ...`
reads several in one process: format 1 with `reports[]` in argument order, each
`{port_id, ok, report}` or `{port_id, ok: false, error: {code, message}}`. Each
report, or refusal code and message, is what the single-port command returns
for that port (the refusal's `details` and `presentation` are omitted); one
port's refusal never fails the others. Maintenance collection uses it to load the
catalog once per batch instead of once per port. `capabilities` advertises `port_capability_schema`
and `listing_formats` independently from the API and event schemas.
`listing_delivery_carriers` identifies the independently versioned signed
directory carriers a client consumes. `listing_delivery_limits` states the
target, decoded-directory, per-record and definition-index byte bounds the
client applies, and the working-memory element budget with its per-listing and
per-withdrawal charges that replace the released 10,000-entry count. Older clients omit
it and enforce the released bounds in
[Reader generations](SIGNED-CATALOG.md#reader-generations). The `gzip-base64-json-v1` carrier
authenticates the compressed envelope under the existing delegated policy role.
The client checks the bounded decoded length and digest and applies the same
directory revision and replay rules as `json-v1`. It reads the legacy carrier
when the compact target is absent from the signed repository. A failed compact
read leaves the existing installation and admitted directory state available
under their existing validity checks. The listing status digest identifies the
exact decoded directory. For compact delivery, `transport_target_sha256`
reports the independently authenticated carrier digest. The optional compact directory record and the
legacy record share one transaction and authority floor. Older releases with a
compatible library schema can continue to read and renew their genuine legacy
record. The higher admitted directory revision governs a capable reader.
`definition_features` lists the named definition-delivery features this client
implements, including `catalog.policy-decision-v2` for
[entry-bound policy decisions](DEFINITION-DELIVERY.md#decision-binding-schemas).
A publisher's released-reader gate reads it.
Clients may ignore these additive descriptive fields; missing reports never
override operation assessments. Cheap reports on workspace `PortListingStatus` use
already loaded status/action facts. The focused command additionally reads the
existing backup and retained settings inventories for the selected managed
installation, without refreshing upstream or recommendation history. A changed
installation invalidates the focused result. Available management and observed
success are separate: optional observations retain their exact historical scope.

Listing format 7 adds optional inert `compatibility` advice. Explicit exports
to formats 5 or 6 omit only that advice, retaining real acquisition restrictions;
format 5 also preserves guide references as legacy flat steps. Older strict
readers must request an advertised format they understand. Invalid or future
optional advice is unavailable as advice, while ordinary operations continue to
use their own owners. Newly retained user-selected listings carrying this field
use envelope version 3; older envelopes remain readable and older readers must
refuse the new envelope rather than reinterpret its authority.

Listing format 9 adds the optional inert `listed_at` date (UTC, `YYYY-MM-DD`) on which a
listing was first added. Exports at format 9 and later carry the dates, while
an explicit export to formats 5 through 8 omits them. A reader that predates format 9
must request a format it understands.

Listing format 10 adds optional inert `funding_urls`: 1 to 12 distinct public HTTPS
pages where the upstream developers accept funding (an empty list is refused). Exports at format 10 and later carry the links, while an explicit export to formats
5 through 9 omits them.
Retained user-selected listings never carry them. Desktop opens only those exact links.

Listing format 11 adds optional inert `collection_covers`: one to four distinct,
reviewed IGDB cover mappings for a multi-game project. It is exclusive with an
individual `artwork` mapping. The field grants display only. Local artwork choices
keep precedence. Exports to formats 5 through 10 omit the collection while retaining
setup, restrictions and identity. \`capabilities.listing_formats\` advertises 5 through 19.
An export without an explicit format carries the current directory format.
Repository-bound GitHub listings require format 17 or later. Explicit links to a
separate official setup require format 18 or later and are omitted from earlier
exports. Format 19 assigns each listing's automatic cover. A signed row without
a cover uses the normal fallback. Player artwork choices still take precedence.
Retained user-selected listings with collections use envelope version 4. Earlier
retained envelopes remain readable; a collection in an earlier envelope is refused.

Listing format 12 adds optional inert implementation-method and shared-dependency
descriptions. Exports to formats 5 through 11 omit these explanations and preserve
requirements and restrictions. Retained user-selected listings omit the field too,
so an earlier strict retained reader can still open its established launch contract.

Listing format 13 adds reviewed IGDB backgrounds and screenshots. Exports
through format 12 keep earlier descriptive media and omit the new typed records.

Listing format 14 adds reviewed bindings from an original edition to an exact
Core source game, variant and representation. Exports through format 13 omit
those bindings. A current registered file must pass Core recognition and
admission under the selected Game contract before Desktop can use a matching
edition's artwork. The binding leaves the launch requirements unchanged.
The directory format applies independently of the signed carrier.

Listing format 15 adds typed acquisition restrictions (`restrictions`). Exports
through format 14 omit them and keep the derived `download_block_reason`, which
always equals the explanation of the first download hold. See
[acquisition restrictions](CATALOG.md#acquisition-restrictions).

Listing format 16 adds reviewed mod website links that the Mods view can
show for a listing-only port. Exports through format 15 omit the links.
Pending setups and retained launch records use their existing formats.
The current directory supplies links and withdrawals.

The catalog listing document has its own format version with independent field
gates. Format 7 adds advice, format 8 adds GitLab
descriptive observations using provider-qualified project/tag identities, format 9
adds the first-listed date, format 10 adds funding links, format 11 adds cover collections
format 12 adds implementation descriptions, format 13 adds IGDB backgrounds and
screenshots, format 14 adds verified source-edition bindings and format 15 adds
typed acquisition restrictions. Format 16 adds mod website links. Format 17
adds immutable GitHub repository identities. A full directory containing these
identities requires at least format 17. For an eligible historical directory,
`catalog inspect-listings --path listings.json --format-version 8` preserves
advice and GitLab observations and omits the date. A GitLab-bearing directory
requires at least format 8. A reader that understands
only format 6 cannot consume 7 or 8; failed refresh retains its previous accepted
directory. CLI, Tauri and independent refresh share the same Core validation.
Command capabilities and document-format negotiation remain separate.
Readers accept format 1
descriptive directories and format 2 directories with optional
`download_block_reason`. A restriction requires format 2; unknown formats and
invalid reasons are refused. Core uses the restriction for fresh self-service
download options, preview and application. The existing `allowed: false` and
`reason` response drives clients; a client cannot bypass it by retaining an older
preview. Existing registrations, pending setup, Play and registration removal
retain their separate contracts. This additive output field keeps API schema 80
and operation-event schema 3; neither number grants permission or a new command.
Optional per-platform `download_asset_hints` remain advisory within either listing
format. Core consumes them for self-service package ranking when an operational
release does not supply hints. They do not override unavailable acquisition,
authenticate a package, run setup or add a managed operation.
For `setup candidates`, an omitted `--channel` uses Core's authored
`recommended_download_channel`, or stable when absent; an explicit channel wins.
This initial download recommendation never changes an installation's update policy.
Every `--json` result uses this envelope shape (the example is API 78; inspect
the selected runtime's actual version before decoding):

```json
{
  "schema_version": 78,
  "ok": true,
  "command": "status",
  "data": {},
  "error": null
}
```

Human errors use `Error: {safe summary}` and an actual `Next step:` when one
is available, preserving Core's explicit mutation outcome. A stopped operation
uses neutral `Operation cancelled.` wording with any known retained changes or
recovery state. An accepted cancellation request is an acknowledgement; it does
not establish that work has stopped. A failed readback after a known mutation
keeps that mutation outcome separate from the unavailable refreshed state.

`--technical-details` includes redacted technical error context and retained
activity detail. For inert catalog proposal and publication inspections, it
also includes the checked definition or file identities and full hashes. It
does not turn every result into an unrestricted raw diagnostic document.
Human activity entries show their stable ID, catalog-known target, shared
failure summary and observed mutation outcome. Older entries without a structured report do not infer
unchanged files or a resumable operation. Their recorded message and targets no
longer in the current catalog are available only as requested redacted technical
details. Use `activity log <activity-id>` to read any retained phase captures.
Human retained logs preserve newlines, tabs, and Unicode text. Other control
characters are shown as visible escapes (for example, `\u{1b}` or `\r`) so
captured tool output cannot issue terminal instructions. Activity and phase
headers use the same single-line cleaning as other human labels. This display
format does not rewrite retained captures, observed byte counts, truncation or
completion flags, JSON/JSONL data, or the raw game streams from `exec`.
JSON and JSONL keep the original machine error and activity fields.
A new preparation always starts with fresh private work; it does not consume or
automatically delete a failed attempt's retained files.

Known refusal branches attach their own presentation facts for catalog validity
and replay, library versions and locks, changed sources, stale removal reviews,
unfinished recovery, storage and extraction limits, unsupported paths/packages,
and provider API responses. Human summaries give the supported next review or
recovery step without deriving a cause from diagnostics or changing the mutation
outcome. Provider reset times are reported absolute UTC times, not a guarantee
that retry will succeed. Unclassified failures retain the generic presentation.

Errors use the same envelope with `ok: false`, `data: null`, and a stable error code. `--jsonl` emits versioned operation events followed by one final `type: "result"` object. Each event carries `operation_id`, `sequence`, `timestamp_ms`, operation name, optional typed target and parent ID, plus a terminal `result` for success, failure, or cancellation. Event delivery is best-effort; the activity ledger is authoritative after reconnect or restart. Diagnostics never contaminate JSON stdout.

Argument-parser failures also use the machine envelope when `--json` or `--jsonl` is present. Their stable command name is `cli`, their error code is `usage`, and they exit with code 2. The parser's descriptive message may include generated help, so its prose follows help revisions; clients must not parse that wording. Help and version output remain intentionally human-readable even when a machine-output flag is supplied.

The compiled-binary machine contract is exercised on both Windows and Linux CI. These tests treat stdout line count, envelope fields, nested command names, JSONL completion, parser behavior, and exit codes as public integration behavior rather than implementation details.

### Catalog proposal inspection

Maintainer proposal checks use `portcove --json catalog inspect-proposal FILE`.
This inert command reads at most 16 MiB, the signed-catalog bound, and uses core's existing catalog/schema,
source-reference and declared path/contract validators. Its separate format-1
receipt binds the exact input bytes and canonical typed per-port declaration
hashes. It runs before host preferences or a library are opened. It does not
resolve an upstream release, validate an actual artifact/source, qualify gameplay,
establish publisher trust, change a catalog or permit application. Existing catalog
parsing semantics remain unchanged; the check is not signed-definition admission.
Legacy parsing tolerates unknown fields: raw input hashes bind them, but typed
port hashes and declaration checks do not validate discarded fields.
Malformed/duplicate-key inputs and unsupported or unsafe declarations fail.

### Catalog target inspection

`portcove --json catalog inspect-targets [--port ID]... [--platform P]...`
reports, for each requested port and explicit target platform, whether the
managed `install` and the `register_external` routes are offered to a fresh
library, with the reason when not. It runs before host preferences or a library
are opened and uses the embedded catalog; a library whose catalog was updated
since can differ.

- Omitted `--port` inspects every catalog listing and operational port. Every
  request covers at most 4,096 ports; repeated IDs are inspected once.
- Omitted `--platform` inspects every platform Core represents:
  `windows-x86-64`, `linux-x86-64`, `macos-x86-64` and `macos-aarch64`. Any
  other platform is a usage error, not a guess.
- Route offering uses the same predicate as a library's action table, and a
  reviewed acquisition hold withdraws `install` (`route_not_offered`) exactly as
  it does there. Each port
  also reports its catalog presence (`operational`, `listing_only` or
  `not_found`), declared platforms, the reviewed acquisition hold, the download
  restriction, and whether the managed route must resolve a provider release on
  that target. A target where `install` is offered also reports
  `listing_download_refusal: "managed-route"`: a fresh library offers Install
  there instead of the upstream listing download. A library's own
  registration, pending setup or definition hold can keep the download.
- Each listing and operational definition also has a `content_capabilities`
  row for each requested platform. The row reports reviewed provider coordinates,
  loader-dependent mod operations, declared original-file profiles and any
  upstream setup guidance. `requires_reviewed_runtime` means the catalog
  matches a loader contract for that platform. Package review, installed
  state and exact-runtime checks still apply. A declared source profile names
  the recognition route and supplies no compatibility result for local files.
- The report names its `producer`: the source revision the build recorded
  (`PORTCOVE_SOURCE_REVISION`, or `null` when none was recorded), the compiled
  Cargo features that can change catalog or archive behavior, the SHA-256 of the
  compiled `catalog.json` and of the compiled `listings.json` merged into it,
  and `catalog_override` when a qualification build replaced that catalog at
  runtime. The revision is the build's own record, not a proof. Maintenance
  binds results to the producer.
- Each target also reports `qualification`: the recorded Portcove
  qualification matched to the artifact the catalog offers there.
  - `offered_artifact` is `fixed` (a direct-manifest pin or an accepted
    external package, with its upstream ref and SHA-256), `provider_resolved`
    (known only after provider resolution, which this command never performs),
    `user_selected` or `none_offered`. `provider_resolution_required` above is a
    narrower acquisition fact, not this.
  - Each recorded scope (contract, source variant, upstream ref, artifact and
    check version) carries Core's exact-scope `assessment`, its evidence IDs and
    an `applicability`: `offered_artifact`, `other_artifact`,
    `reviewed_release_binding` (the contract's reviewed binding names that
    release), `unbound_release`, `no_catalog_artifact`, `route_not_offered` or
    `source_scope_withdrawn`. A contract's release policy admits sources for any
    release but never qualifies one.
  - `state` is `offered_artifact_qualified` or `reviewed_binding_qualified`
    (passed automated-lifecycle or hands-on evidence; the latter applies only
    if the provider resolves exactly that release), `structural_only` (only
    structural checks passed), `applicable_not_passed` (evidence applies to what
    is offered but none passed, such as only a known failure), `historical_only`
    (no evidence applies to what is offered) or `unqualified`.
    `qualified_refs` names the releases that qualify, and `known_failure`
    covers applicable scopes only. Check versions are reported side by side,
    not ranked.
  - `evidence_route` is `unrecorded`: recorded scopes do not name the route or
    operation that produced them, so the check version is the only operation
    discriminator and a qualified state never says that the offered route
    itself was exercised.
  - `legacy_coverage` repeats the port-wide historical platform arrays, which
    are never artifact-bound.
- Definition trust eligibility and readiness are always `unknown`: a library
  and an installation decide them. Another host's result is never relabelled as
  this target's. The format-2 report is maintenance evidence (#4129), not an
  admission or execution decision; format 1 lacked `qualification`.

### Definition delivery inspection

`portcove --json catalog inspect-definition-delivery` reads the appointed
official definition location exactly as a client verifies it: the compiled
root, signed TUF metadata and the signed definition index. It runs before host
preferences or a library are opened and writes no trust, replay floor or
selection.

- `serving` is `verified`, `not_served` (the timestamp metadata is absent: HTTP
  404 or 410), `incomplete` (metadata is served but a file it requires is
  absent), `unreachable` (including HTTP 403), `expired`, `verification_failed`
  or `not_configured` (this build appoints no location; an invalid compiled
  location is `verification_failed`), with a `reason` when it did not verify.
  Automatic listing refresh shares these states and adds
  `requires_newer_portcove`. That state means the authenticated listings need a
  newer Portcove: a newer listing format, or a chunked manifest this release
  refuses as `update_required`. It is reported even when known definitions
  refresh in the same check (`outcome` `refreshed`). Definition inspection never
  reports it.
- Only a `verified` report carries `provenance` (the authenticated metadata
  versions, digests, earliest expiration and index digest) and `definitions`:
  each indexed definition's namespace, stable ID, revision, target, and the
  target's SHA-256 and length.
- The serving status describes this request only. `not_served` or an outage is
  never evidence that something published earlier was withdrawn. The format-1
  report is maintenance evidence (#4129), not trust or admission.

### Reviewed package layout inspection

Run `portcove --json catalog inspect-package-layout ARCHIVE --platform PLATFORM --size BYTES --sha256 SHA256`
with the publisher's independently obtained size and digest. The command
captures the exact local bytes in temporary storage, verifies them, and uses
the managed archive and layout readers to report directories and program paths.
It supports ZIP and TAR.GZ, plus Linux x86-64 TAR.XZ. Inspect Unix packages on a
Unix host to preserve executable modes. The Unix ZIP and TAR.GZ path uses the
managed profile for a declared executable, which unwraps a lone inner archive.
The command runs before opening a library and does not execute the package or
establish release authority.

### Prepare successor evidence

```powershell
portcove --library CURRENT --json catalog prepare-successor-evidence PORT --predecessor-library PREVIOUS
```

Use two existing, independently admitted libraries. The command checks both
admissions before contacting GitHub. Its bounded, credential-free metadata
requests must confirm the exact current release and asset. It does not download
game archives or write support claims. The machine command is
`catalog.prepare-successor-evidence`. The schema export key is
`successor_evidence_preparation`.

### Package shape inspection

Run `portcove --json catalog inspect-package-shape ARCHIVE --port PORT_ID --platform PLATFORM --size BYTES --sha256 SHA256`
with the publisher's independently obtained size and digest. It verifies and
extracts the bytes like `inspect-package-layout` and prepares them as the managed
installer does for the embedded catalog's route. A reviewed native Mac TAR.XZ
bundle uses the installer’s bounded reader with file links disabled. This
applies only to routes whose embedded definition declares that capability.
The command returns
`catalog.inspect-package-shape` data: `port_id`, `platform`, `sha256`,
`shape_version`, the derived `shape`, its `player_candidates` (path, header
machine and SHA-256; [CATALOG](CATALOG.md#package-shape-player-candidates)),
its `provenance`, the
`derivation_inputs_sha256` of the embedded catalog facts it derived with
(absent for a route outside the embedded catalog) and a comparison `verdict`
against the embedded generated table or explicit fingerprint
([CATALOG](CATALOG.md#generated-reviewed-package-shapes)). The verdict
`status` is `compatible`, `drifted` (with `changes`) or `unknown` (with a
`reason`). It runs before opening a library, executes nothing and establishes
no review; `scripts/package-shape-baselines.mts --record` uses it.

### Listing artifact inspection

Run `portcove --json catalog inspect-listing-artifact ARCHIVE --platform PLATFORM --size BYTES --sha256 SHA256`
for a listing's release archive. It needs no catalog route. It verifies and
extracts the bytes with the same readers; `--platform` selects only the reader
rules. It returns `catalog.inspect-listing-artifact` data: `sha256`,
`shape_version`, the number of regular `files`, the `player_candidates` and
the archive's listing as `names`: every distinct lowercase path component
(directory and file name) of its regular files, sorted, and `leaves`: every
distinct lowercase file name (the last component of each regular file, never
a directory), sorted.
A candidate is a regular file outside any tool, installer or server location
whose header is a native executable. It has its lowercase comparison `path`,
its `display_path` in the archive's own letter case, its platform-true machine
and SHA-256. The machine names the system the header is built for when it is
not the format's desktop host, such as `macho-ios-arm64`,
`elf64-android-arm64`, `elf64-unknown-x86-64` or `pe-xbox-x86-64`
([platform-true machines](CATALOG.md#platform-true-player-machines)).
A Windows desktop player (`pe-<arch>` with no system) also has
`runtime_requirements`: the Microsoft runtimes Core's `windows_runtime`
assessment reads from the package, with
`inspection` (`complete`, `partial`, `unreadable` or `not_windows_program`)
and `requirements`, each with `runtime` (`visual_cpp_2015_or_later`,
`visual_cpp_2013`, `visual_cpp_2012`, `visual_cpp_2010`, `directx_june_2010`
or `dotnet`), the program's `architecture` when assessed, and its evidence:
`files`, the runtime DLLs the player or a DLL shipped beside it imports and the
package does not ship, or the `framework` its `.runtimeconfig.json` names. A
`complete` inspection with no requirements means none among the static imports
and runtime configuration; `partial` lists real requirements and leaves others
unknown. Not assessed: delay-loaded and dynamically loaded DLLs, a .NET
Framework program that imports only `mscoree.dll`, and an apphost with no
`.runtimeconfig.json` beside it. No host is asked, so it
carries no presence or download link. Other players omit the field. It is
additive and decides nothing about catalog, install or launch.
The inspection also lists `manifest_like_members`, in path order: each regular
file whose base name, in any letter case and at any folder depth, is
`portcove-setup.json`, `build-info.json`, `release-profile.json` or
`game.toml`, ends with `.execution.json`, or contains `manifest` before a final
`.json` or `.toml`. Files under `mods/` of the package root (the single
top-level folder when the package has exactly one) are bundled mod metadata
and are left out. Each has `path`, `display_path`, `size` and `sha256` of the
whole file, hashed under the extraction's per-entry bound. A name only
nominates a file for later review: its content is not parsed, trusted or used,
and the list decides nothing about catalog, install or launch. Files inside
archives nested in the package are not opened, so their names are not
assessed. The field is additive.
It runs before opening a library, executes nothing and grants no release or
launch authority. `scripts/listing-package-facts.mts` uses it
([CATALOG](CATALOG.md#generated-user-selected-registration)).

Run `portcove --json catalog classify-listing-names INPUT` with a JSON file of
`releases` (`tag`, `provider_prerelease`), asset names in `assets` and player
program file names in `programs`. It returns `catalog.classify-listing-names`
data: `filename_rule_version`, each release with Core's reviewed `prerelease`
verdict, each asset name with the `role`, `os` and `arch` its filename suggests
and its listing-only `tool_token` and `system_token`, and each program name
with its `tool_token` ([tool veto](CATALOG.md#listing-only-tool-veto)). A filename suggestion never
authorizes a runtime; the facts worker uses it only to veto one. The input is
at most 8 MiB, 50,000 names and 1,024 bytes per name; a larger request is
refused whole. It runs before opening a library and reads nothing else.

`portcove --library PATH --json installation package-shape PORT_ID` lists each
registered installation of the port with `install_id`, `version`, `active`,
`status` and, when `status` is `recorded`, the `record`: shape, derivation
version, provenance and the verdict computed at install. `status` is
`recorded`, `not_recorded` (installations from before #5359), `unrecognized`
(a record from another derivation version or a newer Portcove) or
`manifest_unverifiable`, with the verification error in `detail`. It is
read-only and takes no port lock. Human output of both commands says
`compatible (unreviewed baseline)` when the matching baseline was never
reviewed.

### Standalone package and focused build

`catalog inspect-observation <port-id> <file> --repository-id <numeric-id>`
inspects an inert format-1 or scoped format-2 GitHub observation using the embedded catalog and
shared core release policy, without network access or opening a library. Its
machine command is `catalog.inspect-observation`; `schema export` includes the
additive `upstream_observation_report` format-1 contract. Results distinguish
observed facts, metadata eligibility and unassessed trust/admission. See
[Configured upstream observations](UPSTREAM-OBSERVATIONS.md) for bounds,
comparison inputs, hold reasons and operational evidence.

For another reviewed provider, use `catalog inspect-observation <port-id> <file>
--provider-facts`. That explicit mode accepts inert format-3 GitLab or fixed
manifest facts and emits a version-2 provider report with actual provider
identities. It rejects a GitHub repository-ID argument; GitHub keeps its required
`--repository-id`. Inspection performs no network or library writes. The legacy
`upstream_observation_report` schema remains the GitHub format-1 report contract;
provider report versioning and evidence boundaries are described in the
[observation contract](UPSTREAM-OBSERVATIONS.md#additional-reviewed-providers).

Alpha 1 and Alpha 2 used unversioned CLI archive names. Later release assets
include the version and platform. Check the [download guide](DOWNLOADS.md#published-previews)
and the asset list for the chosen release.
Each archive contains one executable named `portcove` (`portcove.exe` on Windows). The CLI runs without
Portcove Desktop, and Desktop runs without a separately installed CLI. Download
the archive matching the host operating system and processor from the exact
versioned release; a CLI archive is not a graphical or cross-platform portable
application.

From a source checkout, build only the public CLI and its shared core with:

```text
cargo build --release -p portcove-cli
```

That command does not build React/Tauri or require Node, pnpm, the Tauri CLI,
WebView development packages, or the frontend dependency tree. It does require
the repository's pinned Rust toolchain and the host prerequisites of the Rust
dependency graph. Released binaries use native operating-system facilities;
Linux requires the normal C runtime and D-Bus/secret-service integration when
saved credentials are used, while Windows and macOS use their system credential
stores. Standalone means independent of Desktop, not dependency-free.

See [Releasing](RELEASING.md) for exact archive names, checksums, package limits,
and the transition from Alpha 1 and Alpha 2's unversioned CLI archive names.

### Discovery

Read the selected runtime's contracts and current observations before choosing a
mutation. `catalog check-capabilities` checks definition-template requirements;
`capabilities` describes the CLI itself.

```text
portcove --json capabilities
portcove --json schema export
portcove --json schema export --contract output
portcove --json catalog check-capabilities requirements.json
portcove --json catalog export
portcove --json catalog list
portcove --json catalog show <port-id>
portcove --json storage
portcove --json doctor
portcove --json plan <port-id>
portcove --json paths <port-id>
portcove --json backup list <port-id>
```

Call `capabilities` rather than assuming commands or platforms. It reports both the machine `schema_version` and the running `product_version`; integrations should branch on advertised capabilities instead of parsing either version string. `raw_stream_commands` identifies commands such as `exec` that intentionally cannot use the advertised machine formats. Generate bindings from `schema export` when useful, and tolerate additive object fields within a schema version. Portcove's own desktop declarations are checked against that export by `just check-rust`, including all catalog adapters, shared enum values, and the top-level fields of transported DTOs.

`catalog check-capabilities <file>` reads a bounded local requirements document
without opening the library or making network requests. Its report distinguishes
unknown templates from unsupported contract versions. A valid check exits 0 even
when `data.compatible` is false; invalid requests fail normally. Matching installed
template versions does not authorize loading, installation or execution. See the
[request format and limits](DEFINITION-DELIVERY.md#implemented-engine-capability-negotiation).

Completed [#30](https://github.com/boburning/portcove/issues/30) and
[#243](https://github.com/boburning/portcove/issues/243) provide the scoped public
contract and reference-consumer proof. Use the [current reference compatibility
window](INTEGRATION-AUTHOR.md#discover-and-bind) and
[document-specific schema history](reference/cli-schema-history.md), including
unknown consequential values and required readback. Alpha may make announced
breaks; negotiate the selected runtime rather than infer compatibility from its
product version. Later gaps need their own demonstrated owner and migration.

`doctor` is a local, network-free, read-only host report. Observation commands such as `status`, `activity`, `storage`, and `doctor` do not advance cancellation or lifecycle recovery merely by opening core state. A later mutating command, desktop startup, or explicit desktop orphan-discovery pass performs locked recovery; a repair-plan read can therefore report a retained journal before that pass. It returns the current platform, library capacity, catalog/installation/source counts, one typed entry for each optional host tool Portcove can use, and a repair plan. The repair plan distinguishes retained private preparation from other partial lifecycle operations, cleanup-pending private trees, missing registered install paths, and untracked final directories. It proposes an action but never mutates or deletes files. Tool state is `available`, `missing`, `misconfigured`, or `unsupported`; an available tool includes its resolved path and whether it came from an environment override, saved host preference, or reviewed discovery. Missing optional tools do not fail the command because callers may never select a port or source format that needs them. An invalid environment or saved path remains `misconfigured` instead of silently falling back to another executable. `status` and `doctor` never initialize missing per-port settings; their in-memory defaults come from the catalog, choosing stable when offered and otherwise the port's first declared channel. A later policy-only change persists that same catalog default.

`installed_port_count` counts durable same-port active installation pointers, including retained installations absent from the current catalog; previous and staged installations do not inflate it. This metadata count does not verify runtime readiness. Doctor can enumerate malformed lifecycle rows without making them available to recovery. Its additive `repair.journal_diagnostics` reports complete enumeration separately from decoded row count, per-row validation problems, and whether dependent orphan/backup assessments were completed. Missing diagnostics in an older response means coverage is unknown. A successful command/envelope means the report was produced, not that the library is healthy: any repair item or journal problem requires attention. Malformed rows have a SQLite row locator, static validation stage/reason and bounded untrusted identity observations; they carry no verified ownership or filesystem authority. Preserve retained rows and files and obtain support for review. Doctor never retries, normalizes, deletes or repairs this state. Database/query/iteration failures and the 4096-row diagnostic bound return the existing error envelope and nonzero exit instead of a partial or healthy empty report. Strict mutation, recovery and ordinary operation inventories still refuse malformed state.

`catalog compare PORT_ID` compares explicit game relationships through the same Core
query as Desktop. Optional `--edition`, `--platform`, `--environment`, repeatable
`--require` and repeatable `--source-profile` describe the comparison context.
An explicit source context is hypothetical; an explicit environment is not a
claim that this device was tested. A suggestion that still needs original files
lists them as `Requires these original files before setup: Label (id)`. `--refresh` reuses the configured release
provider and its normal cache/network policy; `--evaluated-at` pins the Unix-seconds
replay clock. The default query does not create a new polling or discovery service.

```sh
portcove --json catalog compare render96ex
portcove --json catalog compare render96ex --refresh --require multiplayer
```

Missing optional evidence yields visible alternatives and honest limitations, not
an invented winner. The response includes scoped observations, per-dimension
results, eligibility, coverage and diagnostic scores; it never changes an installed
project, save, source, channel or pin. See the
[recommendation policy](reference/port-recommendation-policy.md) for evidence,
freshness, corrections and privacy boundaries.

`catalog list` is a concise port array and `catalog show PORT_ID` retrieves one port. The human detail view includes the catalog-owned installation method, required game/BIOS labels and verification method, saves/settings behavior, and upstream state without exposing adapter IDs. For a user-prepared runtime, it also lists each accepted platform/version, exact package filename, byte count and SHA-256, and executable from the definition. Keep the catalog's manual preparation steps and required player inputs; return with the displayed external-preview command on the matching platform for exact-file review. The runtime remains user-owned and Portcove does not download or update it. These catalog facts describe accepted inputs; registration and current operation eligibility are assessed separately. `catalog export` returns the complete versioned `CatalogDocument`, including every source profile referenced by a port and its optional additive presentation object. External frontends should use that document when they need accepted source extensions, exact multi-file or disc requirements, source labels, or presentation facts instead of copying Portcove's embedded catalog. Older catalogs can omit presentation; consumers must handle that absence explicitly.

### Output placement and per-port relocation

Inspect future placement and request the relevant read-only preview or move plan:

```text
portcove --json output show <port-id>
portcove --json output preview <port-id> [path]
portcove --json output move <port-id> <path>
```

Changing future placement does not move an existing installation. After reviewing
the exact destination and fingerprint, choose the applicable setting action:

```text
portcove --json output set <port-id> <path> --expected-preview <sha256> --yes
portcove --json output reset <port-id> --expected-preview <sha256> --yes
```

Relocation is a different operation. Apply its exact reviewed plan only when the
copy, authority change and old-copy cleanup are intended:

```text
portcove --json output move <port-id> <path> --apply --expected-plan <sha256> --yes
```

It covers that port's recorded versions; sources, saved data and backups stay in
their central locations. A pending old-copy cleanup leaves the new paths
authoritative and is reported explicitly. See the retained
[placement](reference/cli-schema-history.md#api-23) and
[relocation](reference/cli-schema-history.md#api-25) contracts for capacity,
ownership, stale-plan and recovery guarantees. This is separate from a
[whole-library move](#move-a-library), which retains the original library as a
recovery copy.

### GitHub authentication

#### Anonymous use

Authentication is optional. Anonymous operation remains supported, while a GitHub user token raises the API allowance and lets unchanged conditional requests return `304 Not Modified` without consuming the authenticated primary limit.

#### Device sign-in

```text
portcove auth login
```

`auth login` uses GitHub's device authorization flow with Portcove's public GitHub App client ID. Desktop can use this sign-in, or a configured token, to submit a reviewed bug report or feedback as an issue on `boburning/portcove` under the signed-in account, only when the player chooses Submit. `PORTCOVE_GITHUB_CLIENT_ID` can override it at runtime or build time; an explicitly empty override disables device login. Its polling wait is asynchronous, follows GitHub's pending and slowdown intervals, reports expiry or denial as typed errors, and can be cancelled with Ctrl-C. Authentication calls fail after ten seconds without a connection, fifteen seconds without response progress, or sixty seconds overall; a retry starts a new intent, so an older delayed token or device completion cannot replace it or a later logout.

#### Supply a token

```text
portcove auth set-token
```

`auth set-token` reads interactively with hidden input, or from standard input when `--stdin` is present. A token is deliberately never accepted as a positional option because command arguments can be exposed through process inspection and shell history. Tokens saved by either flow go to the operating-system credential store. For scripted input, use the explicit standard-input route, for example in
PowerShell:

```powershell
Get-Content $tokenFile -Raw | portcove --non-interactive --json auth set-token --stdin
```

#### When no secure credential store is available

Saved GitHub credentials, the SteamGridDB key and the portability authority all use
the operating-system secure credential store: Windows Credential Manager, the macOS
Keychain, or a Secret Service provider such as GNOME Keyring or KWallet on Linux. If
the host has no usable store, these commands fail with presentation key
`credential_store_unavailable`; if the store is locked or refuses access, with
`credential_store_locked`. `auth` and `artwork steamgriddb` commands reach the store
before changing anything, so they report `mutation_state: no_changes` and offer no
state review. `library import` and `library move` read the portability authority
after copying files; there the state stays as their transfer journal records it, and
the usual review of activity and resume or abort applies. `library export` may have
prepared its lock before reaching the store, so it also keeps the review step. Unlock the store or allow
access, or on Linux sign in to a desktop session that runs a keyring service, then
try again. GitHub downloads can still use `PORTCOVE_GITHUB_TOKEN` for the current
process.

#### Inspect or remove credentials

```text
portcove --json auth status
portcove --json auth logout
```

`auth logout` removes that saved credential; it cannot remove an
environment-provided token.

Automated frontends normally provide `PORTCOVE_GITHUB_TOKEN` in the child-process environment and avoid interactive auth commands. `auth status` reports the credential source, the selected variable name for an environment token, the GitHub login, and rate-limit headers. The token value stays private.

Authentication does not bypass original game-file, artifact, source or operation checks.

## Find and relink game files

`source reuse PROFILE_ID` reinspects one saved registration without replacing its
baseline or changing originals. It reports each integration's actual source
contract separately: a listed edition, a potential match, an incompatible edition
or unavailable/changed files. A recognized identity is not complete setup or
gameplay verification. Informational admission remains informational, with its
legacy evidence gap and additional checks visible. For example, 2Ship lists
Majora's Mask USA 1.0 and USA GameCube, while Zelda64 lists USA 1.0 only.
One shared profile does not make the GameCube edition compatible with Zelda64.
Fresh setup also checks known editions before accepting an explicit replacement,
reusing a saved original or registering an inbox candidate. A known excluded
edition leaves the saved registration unchanged and names the required edition.
Unknown informational inputs retain their existing admission and additional checks.

In Desktop Add games, **Use saved original files** checks the existing location
and opens an eligible integration's ordinary setup review without another file
picker. Core rechecks the exact registration and keeps its source lock through
installation. **Repair moved file location** uses the existing same-content
relink plan; changed or substituted bytes are refused and the saved identity is
not silently replaced. Repair is a location change, not original-file movement
or deletion. Other originals, installed runtimes and player data retain their
own contracts. Original-game reuse and BIOS selection remain separate.

Use `catalog show PORT_ID` to identify the applicable game-file or BIOS profile.
A saved discovery folder, an inspected candidate and a registered source are
different objects; none alone grants installation or launch permission.

| Task                                 | Command                                                        | Mutation boundary                                                                                                                                                                                                                                                                                                      |
| ------------------------------------ | -------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Inspect a registered source          | `source inspect PROFILE_ID`                                    | Reads current facts without changing bytes or the saved baseline.                                                                                                                                                                                                                                                      |
| Compare registered bytes             | `source verify PROFILE_ID` or `source verify --all`            | Rechecks the saved baseline; bulk results need per-profile inspection.                                                                                                                                                                                                                                                 |
| Find possible files                  | `source discover --root PATH --profile PROFILE_ID`             | Reads only the requested scope; candidates remain unregistered.                                                                                                                                                                                                                                                        |
| Save discovery folders               | `source roots add PATH` / `source roots relink ROOT_ID PATH`   | Changes the saved search input, not source registration or files.                                                                                                                                                                                                                                                      |
| Save games to the Library            | `games add PORT_ID...` / `games list` / `games remove PORT_ID` | Saves an explicit Library entry only: nothing is downloaded, registered, installed or launched. Repeats are idempotent, installed or registered games are reported as already in the Library, and one command accepts at most 512 IDs. Removing an entry leaves installations, registrations and game files unchanged. |
| Register a known file                | `source add PROFILE_ID PATH`                                   | Validates and saves its location; does not copy, move or upload it.                                                                                                                                                                                                                                                    |
| Correct a registered file's location | `source relink PROFILE_ID PATH`                                | Review only until the same inputs are applied with the returned fingerprint.                                                                                                                                                                                                                                           |
| Forget a registered file             | `source remove PROFILE_ID`                                     | Requires confirmation and removes only the reference.                                                                                                                                                                                                                                                                  |

### Install several reviewed games once

`games batch-plan PORT_ID...` reviews first installs for up to 512 games and
changes nothing. It shows a plan digest for each game that is ready, and a
reason for each game that is waiting. `games batch-run --item PORT_ID=PLAN_SHA256
...` asks once, saves each game to the Library, and then installs each listed game
through the ordinary reviewed installer. Before each game runs, Portcove plans it
again and authorizes it fresh. A game whose plan changed, or that needs a decision
such as shared preferences, waits for review while the others continue. The batch
stores no authorization. No game is launched, and an already installed game is not
reinstalled or updated.

The review also adds up what the ready games need together: known downloads
(releases, bundled runtimes and required extras) and, for each drive, the
temporary space every game on it needs against the space free there. A drive can
be short for the whole batch even when each game fits alone; the review says so,
and each game is checked for space again before it runs. Games whose space needs
are unknown are named. Final installed sizes are not estimated. Two games that
would install into the same folder are never both ready: the later one waits
until one of them gets a different install folder.

`games batch-cancel BATCH_ID` stops games that haven't started; a running install
keeps its ordinary cancellation and cleanup boundaries. After an interruption,
`games batch-resume BATCH_ID` checks committed state first. It never repeats a
finished install. A game left mid-run with nothing committed is marked interrupted
for renewed review, not retried. `games batch-show BATCH_ID` reports each game's
state.

### Remember a choice and set up games when they become ready

`games intent PORT_ID MODE` remembers what Portcove does about one game over
time. `discover-only` is the default and stores nothing. `notify` reports the
game once each time it becomes ready to install. `set-up-when-ready` saves it to
the Library and installs it without another confirmation when it is ready.
`ignored` keeps Portcove from suggesting it. A choice is consent policy, not
an authorization. Adding a folder or saving a game never chooses a mode for
you, and choosing another mode withdraws standing setup.

`games notices` shows whether ready notices are on; `games notices off` turns
them off in one step and `games notices on` turns them back on. Notices are on
by default, but only a game you chose `notify` for is ever reported. While they
are off, `games intents` reports no game as newly ready and says so; no game's
choice, readiness or acknowledgement changes, so turning notices on again
reports ready games you were not yet told about, once each. Turning notices off
never starts or stops automatic setup, which is withdrawn per game or per folder.

A notify or set-up-when-ready choice remembers the game's release channel and
the registered copy of its own files at the moment you choose. (Shared
prerequisites such as a BIOS are checked by the ordinary install review.) If a
different copy is registered later, the chosen copy is removed, or the game's
channel changes, the game waits with that reason instead of being set up from something
you did not choose; choosing the mode again accepts the current files and
channel. A choice made before any files were registered uses the first files
that arrive.

`games intents` uses the ordinary first-install planner to reassess up to 512
notify or set-up-when-ready choices per call. When more remain, the next call
continues from its saved position, including after a restart. Standing setup
keeps its own position. The assessment leaves your saved choice intact and
reflects changes to files, catalog contracts and tools on a later pass.
Each game shows `installed`, `ready` with its plan digest, or `waiting` with the
reason. `games intents-acknowledge --item PORT_ID=PLAN_SHA256` marks a ready
game as seen. It is reported again only when its ready plan changes.

For an installed game, `installed` also shows its maintenance state under its
own saved channel and update policy: the active version, the earlier version
Portcove keeps (whether a rollback to it is allowed is shown by the game's
actions), whether the game is busy (running, launch recovery pending, an update
downloading or verifying, or an unfinished install, update or data change), any
staged version,
and the newer release the last update check found for exactly this installed
version, artifact and runtime on that channel, if any. A check made before an
update, reinstall, rollback or channel change no longer counts, and a release
that is already staged is shown as staged, not available. A notify-mode game is
reported once per newly available release; acknowledge it
with that release's SHA-256 as `PLAN_SHA256`. Assessing reads saved state only:
it does not check for updates, download, stage or activate anything. The
existing update check and update policy own those, and standing setup never
updates a game.

`games setup-ready` runs one standing-setup pass. Each set-up-when-ready game
that is ready gets its own one-game batch. If a required registered original
is unavailable, its game waits without spending an attempt and can become
ready again when the same file or folder returns. Before the batch starts,
Portcove checks that the original is available and the choice still stands.
The game is re-planned and freshly authorized for the batch. Play remains an
explicit action. Standing setup leaves installed games in place. After
uninstalling, choose a mode again before the game can be set up or reported.

Portcove retries a failed setup on a later pass while the game is ready, up to
three failed attempts for the same plan. A changed plan becomes eligible again.
Only lasting failures count, such as a rejected download or an unsupported file.
A temporary failure never counts: a network problem, a download site's rate
limit or server error, too little free space, another task or program holding
the game or a needed file, an incomplete list from the download site, or an
interrupted run. Portcove records it with a next-attempt time and runs the same
plan again after that time. The output shows it as `Next attempt:` with a UTC
time. The wait starts at five minutes and doubles up to six hours while the
same cause repeats. A rate limit waits at least until the reset the site stated,
up to one day. No new upstream version is needed. Folder setup follows the same
rules.

Closing or restarting Portcove, or interrupting `games setup-ready` with
Ctrl+C, stops the running setup cleanly: Portcove records the stop before it
exits, and the game continues on the next pass. A clean stop never counts.
When Portcove instead ends without settling the run (a crash, a forced end or a
power loss), the next start retries it on the next pass, then backs off. Three
such stops of the same setup in a row, with no download progress between them,
make the failure lasting, so a setup that keeps ending Portcove does not repeat
forever. Received bytes of that setup's own downloads that grew since the last
stop show the run was moving, and the count starts again; another game's
download does not. Once Portcove starts closing, no further game's setup starts
in that pass. An operating-system shutdown or sign-out that ends Portcove before
it can record the stop may count as an unclean stop. That is harmless while the
download keeps progressing; three in a row with no progress make the failure
lasting.

Each pass gives one game at most four hours, for set-up-when-ready games and
folder setup alike. Then Portcove stops that game's setup at its next safe point,
keeps the received bytes, and moves on. The game continues on the next pass
without spending an attempt. A game with a pending retry goes after the games
without one, oldest attempt first, so the same slow game never goes first every
pass. Installs you start yourself are never under this limit. A choice that
reached three failures in a Portcove version before this rule gets exactly one
more attempt: a temporary failure then waits as usual, and a lasting one
reaches the limit.
If an earlier Portcove version spent all three attempts while your registered
original was offline, reconnect it and repeat
`games intent PORT_ID set-up-when-ready`. Then run `games setup-ready`. The renewed
choice reuses the same registration.

Each pass first settles setup batches left mid-run by an interruption, against
committed state, before starting anything: an install that was committed counts
as ready, and a game with nothing committed and no unfinished install or update
journal is marked interrupted. A game whose earlier work hasn't finished
recovering stays in progress and waits with that reason; nothing new starts for
it and nothing is counted. Only batches whose in-progress games are all
set-up-when-ready games are settled this way; other interrupted batches stay in
progress for you to continue with `games batch-resume`. An interruption for a
set-up-when-ready game is recorded as a temporary failure for that plan: a
clean stop, or an unclean one counted as described above. Batches
another process is still running, and games another operation holds, are left
alone.
The same pass also applies eligible mod updates for setups that allow them; see
[unattended updates](#unattended-updates). The desktop app runs the same pass after a library opens, after the catalog or
registered files change, and after a choice is saved. Only one pass runs at a
time across windows and the CLI; a busy pass is tried again about 30 seconds
later. Nothing runs while Portcove is closed.

### Set up games from a chosen folder

`games folder-setup ROOT_ID MODE` turns automatic setup on or off for one saved
game-file folder (`ROOT_ID` comes from `source roots`). It is off by default, and
adding a folder never turns it on.

| Mode                  | What is set up                                                          |
| --------------------- | ----------------------------------------------------------------------- |
| `existing-and-future` | Eligible games already in the folder and any found there later.         |
| `future-only`         | Only games whose files were not in the folder when you chose this mode. |
| `off`                 | Nothing; turning it off never changes installed games.                  |

`future-only` lists the folder when you choose it and remembers every file and
subfolder there, whether or not Portcove recognizes it yet. A file is
remembered by its path inside the folder and size, and also by its size and
exact modification time, so renaming or moving it inside the folder does not
make it new. A game stored as a folder counts as already there if its folder
or any file inside it was. Those files are never set up by this choice, so restarts,
rescans, repeated events, catalog changes that recognize more files, and clock
changes never enroll them. The folder must be available when you choose it.
Relinking the folder to another location remembers the files already there
too; if that location cannot be listed, automatic setup for the folder is
turned off. Choosing a mode again records a new boundary.

`games setup-ready` handles these folders in the same pass as
set-up-when-ready games, at most four folder games per pass; later passes
continue. For each matched file in the folder, Portcove:

- skips a game that is installed, is part of an unfinished batch, or has its own
  remembered choice (that choice wins, including `ignored` and an uninstall);
- waits, without installing, when more than one game can use the same files,
  until you run `games folder-setup-choose ROOT_ID --files PROFILE_ID --game PORT_ID`.
  It never sets up every fork or switches implementations on its own;
- registers a file that is not yet registered where it is, after checking its
  current bytes, and only inside the folder. With `games folder-setup-copy
  ROOT_ID on`, it instead copies only that game's required files (the exact
  file, ZIP or file set the source contract admits) into Portcove's game-file
  folder and registers the copy, so games that read their originals at launch
  do not need this folder connected. Originals are never moved or deleted; the
  choice is off by default, survives boundary changes and applies to later
  registrations. It never replaces a different copy you already use;
- then installs the game with an ordinary one-game batch that re-plans and
  freshly authorizes it. It never launches a game.

Problems that can pass on their own, such as being offline or the game being
busy with another task, are reported as waiting and are not counted. A game
whose files cannot be registered or whose install fails is tried again only up
to three times with the same plan or file; it becomes eligible again when that
changes. Each pass plans at most 32 folder files and looks up at most 4,096
matches. Matches the library already settles, such as installed games or
games waiting for the player's choice, cost no planning, so they do not hold
back a new file elsewhere in the folder. Checking whether a file was already
there reads at most about 8,192 files and folder entries per pass. Each available folder gets an equal share of
these bounds, and each pass continues where that folder's last pass stopped. It
starts over after the folder's last match, after a new scan, when automatic
setup is turned on again or changes which files it includes, and after the
folder is relinked, so every match is reached. Picking which game to set up
keeps the position. Scans saved before format 13 have no stored matches and
start from the first match each pass until the folders are scanned again.
Turning automatic
setup off takes effect before the next file is registered or installed, even
during a pass. An unavailable folder waits and keeps its setting. Removing a folder ends its automatic setup.
`source roots profiles --root ROOT_ID` lists the game-file profiles the last
scan matched anywhere in that saved folder, including matches beyond the
report preview, and marks the ones several games can use so you can choose one
with `games folder-setup-choose`. It reads only.
`games folder-setups` lists folders with automatic setup turned on, their
implementation choices, local-copy choice and recent failures, and changes nothing.

Automatic setup never writes to Steam or Playnite. Playnite shows a newly
prepared game on its own next library refresh; adding it to Steam remains the
separate per-game review described in
[integrations](INTEGRATIONS.md#automatic-setup-and-frontend-handoff).

A self-contained installation launches from its verified installed data
without its registered original, which is then needed only to repair, rebuild
or prepare again. Portcove decides this by what launch would still hand the
game: an installation is never self-contained when launch exports the original
(`source_environment`), copies it again (managed initialization, or a runtime
source file or set that is not sealed or prepared) or passes it as an argument.
In practice this covers sealed source-only preparations, prepared
upstream/Libultraship installations with a prepared runtime input, managed PS1
raw sets (the BIOS is still read at launch) and retained cartridge builds whose
launch reads only installed files. Other games still need their original
present and unchanged. When it is missing because its saved game-file folder
is disconnected, readiness names that folder (`source_folder_unavailable`) and
says to connect it.

### Register and inspect

`source inspect PROFILE_ID` inspects an already registered source and takes no
path argument. To review an unregistered candidate, use
`source inbox import PROFILE_ID PATH` with the intended mode, then apply only
its returned plan; use `source add PROFILE_ID PATH` for deliberate current-location
registration. Discovery itself does not register a candidate.

`source add` validates the configured extension plus any exact SHA-1 and SHA-256 allowlists before recording the source reference. A source that matches the game name but not the required revision fails with `source_invalid` and exit code 5. An `upstream-validated-disc` profile is deliberately two-stage: registration records and later rechecks the local ISO/CHD container, while exact retail-revision admission is delegated during setup to a checksum-verified upstream extractor with fixed catalog arguments. Extractor rejection is returned as the same structured `source_invalid` failure before the game can launch.

### Use a location, copy or move game files

The Source Inbox route can review three different consequences. Registration
through ordinary `source add` still uses the selected file in place.

| Import mode            | Consequence of applying the reviewed plan                                                                                                             |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| `use-current-location` | Validate and register the selected original location without copying its bytes.                                                                       |
| `copy`                 | Publish a checked managed copy and register it; keep the original.                                                                                    |
| `move`                 | Register the checked managed copy, then remove the original only within the separately authorized Move. Failed cleanup reports the retained original. |

Inspect the profile folder or scan it with the existing bounded route:

```text
portcove --json source inbox path <profile-id>
portcove --jsonl source inbox scan <profile-id>
```

`source inbox open <profile-id>` additionally creates the validated profile folder
and asks the host file manager to open it. For an explicit Copy, first review:

```text
portcove --library <path> --json source inbox import <profile-id> <source-path> --mode copy
```

After checking the source, registered state, destination, byte requirement and
plan fingerprint, apply that same selection:

```text
portcove --library <path> --jsonl source inbox import <profile-id> <source-path> --mode copy --apply --expected-plan <sha256>
```

Changing mode requires a new review. Move also requires its separate confirmation
(`--yes` for an authorized unattended caller); generic registration or Copy
consent cannot authorize removal of the original. A checked-copy reuse does not
remove that Move consequence. Retain any reported original or private recovery
material and follow the actual result. The [source-import contract](reference/cli-schema-history.md#api-32)
retains version-specific directory-member, capacity, locking and interrupted
publication guarantees.

### Saved discovery folders

Saved game-file folders are explicit catalog-wide discovery inputs, separate from
profile registrations:

```text
portcove --library <path> --json source roots list
portcove --library <path> --json source roots add "D:\Games"
portcove --library <path> --json source roots relink <root-id> "E:\Games"
portcove --library <path> --json source roots remove <root-id>
portcove --library <path> --json source roots scan
portcove --library <path> --json source roots snapshot
portcove --library <path> --json source roots matches --kind exact --offset 0 --limit 64 --root <root-id> --scan-id <scan-id> --profile <profile-id>
```

Adding requires an available directory and returns the existing stable identity
when the same canonical folder is already saved. Listing retains unavailable
folders so a disconnected drive does not erase user intent. Relinking preserves
the root identity after a mount or path change. Removing forgets only the saved
folder; it does not modify files, source registrations, or managed installs.
Scan uses the shared bounded discovery limits described below, records their exact
values with the resulting candidates, and replaces the prior snapshot only after
success. Snapshot reads that evidence without scanning or registering candidates.
Matches reads the recorded matches in pages of 1 to 512 (default 64), exact
candidates or preliminary selections, in stored order, optionally only inside one
saved folder or for a specific `--profile`. The profile filter applies before
paging, including beyond the snapshot preview. Each page names its
`scan_id`, `total` and `next_offset`; passing
`--scan-id` from an earlier page refuses with a conflict when a newer scan has
replaced it, so pages never mix two scans. Older inline reports are paged from
the report itself with a null `scan_id`.

#### Games installed by Steam, GOG or Epic

Engine remakes and source ports often need files from a PC original you
installed through a game store. `source roots stores` lists the game folders
those stores recorded on this computer so you can search one:

```text
portcove --library <path> --json source roots stores
portcove --library <path> --json source roots stores --profile bstone-aliens-of-gold-originals
portcove --library <path> --json source discover --root "<store game folder>" --profile <profile-id>
portcove --library <path> --json source roots add "<store game folder>"
```

Each entry gives the `store` (`steam`, `gog` or `epic`), the store's `title`,
the canonical existing folder `path` and `saved_root_id` when that exact folder
is already a saved game-file folder. A known store product has an optional
`product_id`. A reviewed product-to-profile mapping can add an
`original_folder` with the source profile and candidate path. Desktop offers
the reviewed Steam or Windows GOG original folder directly in compatible setup.
Portcove ships the mappings in its reviewed `catalog/store-original-layouts.json`
data. Each mapping binds a store product to an existing source profile and
declares the relative original folder and any required child directories.
Use `--profile <profile-id>` to request suggestions for one known source profile.
For Blake Stone, this selects the Aliens of Gold or Planet Strike child folder
inside the Steam anthology. Without a selected profile, the anthology has no
`original_folder` suggestion. The individual Steam and GOG products can suggest
their corresponding original folder without that context. A different selected
profile gets no hint, and an unknown profile is refused before store metadata is read.
The normal source check still validates the original file set.
`checked_stores` names the stores whose
metadata this system can read; a store missing from it was not checked, which
is different from having no games installed. Steam libraries come from the Steam
client's `steamapps/libraryfolders.vdf` and each library's
`appmanifest_*.acf` (`appid`, `name`, `installdir`) on Windows (registry and Program
Files locations), Linux (`~/.steam/steam`, `~/.local/share/Steam` and the
Flatpak client) and macOS. A linked `steamapps` folder is read as the folder it
resolves to. GOG installs come from the Windows `GOG.com\Games` registry
entries and Epic installs from the Epic Games Launcher's `Manifests\*.item`
files on Windows, so on Linux and macOS only Steam is checked. Heroic, Lutris
and other launchers are not read.

The list is a suggestion only: it never saves a folder, registers files,
records setup intent or changes anything in a store's folder, and the store's
title is a label, not an identity. Exact source checks decide whether any file
matches. Store metadata files are read up to 1 MiB each, at most 4,096 games are
listed and 16,384 entries are read from each manifest folder, and these are
skipped and counted in `skipped_entries`: an `installdir` that is not a single folder name, a library
listed by Steam or a game location that is relative or missing, unreadable
metadata, and a folder that is a filesystem root, your home folder or contains
this Portcove library. `limited` reports a reached bound. A store that cannot be
read leaves the list shorter rather than failing.

Classic Steam DOOM 3 (9050) can suggest its install root when it contains
`base`. Resurrection of Evil (9070) can suggest a root that contains both
`base` and `d3xp`. The existing source check verifies the complete required
PK4 set before registration. Use the file picker if the store provides no
unambiguous compatible folder suggestion.

Files inside a game a store installed can be copied into Portcove or used where
they are, but not moved. Before a Move, Portcove reads every install record of
each store this system can check, with no count limit: every Steam library and
app manifest, every GOG registry entry and every Epic manifest. The suggestion
list bounds above do not apply. A Move import is refused with a `conflict`
error when its original is inside a recorded game folder or a Steam library's
`steamapps` folder, when it is a folder that contains one of those (a folder
Move removes the whole folder at the end), or when any folder on its path is
named `steamapps`. These refusals carry `store_ownership: store_owned` and name
the store, because the store's game would lose the files. An unfinished Epic
install is protected too.

If any record cannot be read, Portcove cannot confirm that the files are safe
to move. The Move is then refused with `store_ownership: not_checked`,
`unchecked_stores`, the first `unread_record` and the `unread_records` count.
Unreadable records include a damaged or oversized `libraryfolders.vdf`, app
manifest or Epic manifest, a relative or inaccessible recorded location, and a
GOG registry entry that cannot be read. A record whose folder no longer exists
is not a problem: nothing is installed there. Copy and Use current location
remain available, and Move works again once the records can be read.

### Disc formats and optional tools

`tool list` identifies each fixed tool's purpose, effective resolution and
official setup reference. `tool set-path TOOL_ID EXECUTABLE_PATH` saves a path
only after the tool's fixed probe succeeds; `tool clear-path TOOL_ID` clears the
saved choice without removing an environment override or modifying a library.
Optional tools are needed only for the selected source/preparation route.

Managed PlayStation recompilation profiles accept CHD sources. Pass one `.chd` path for a single-disc title. For a declared multi-disc title such as Final Fantasy VII, pass one directory containing exactly the required `.chd` files with filenames that sort in disc order:

```text
portcove --library <path> --json source add twisted-metal-4-psx "D:\ROMs\Twisted Metal 4.chd"
portcove --library <path> --json source add final-fantasy-vii-psx "D:\ROMs\Final Fantasy VII"
portcove --library <path> --jsonl ensure mortal-kombat-4-recompiled --source "D:\ROMs\Mortal Kombat 4.chd" --bios "D:\BIOS\scph1001.bin"
```

Portcove uses `chdman` only inside operation-specific staging to validate normalized disc content or perform a catalog-declared conversion. It checks `PORTCOVE_CHDMAN`, `PATH`, its own executable directory, `MAME_HOME`, launcher-provided `RETROBAT_ROOT` paths, EmuDeck's backend tool path, and the normal MAME/Batocera system paths. A missing tool fails with structured `searched_paths` and `setup_hint` details; Portcove never silently downloads an executable. A declared `--bios` is independently checked against its catalog source profile, registered for future updates, passed to the reviewed generator, and removed from staging after its generated backend is built. Managed PS1 runtimes mount the original registered CHD by default. A reviewed multi-disc entry may instead retain numbered raw tracks and deterministic cue sheets when the upstream runtime cannot read CHD; Portcove verifies the extracted aggregate against the registered source, marks every retained disc file critical in the immutable install manifest, and still rechecks the original CHDs before launch. The manifest-covered base config uses relocatable relative cue paths. Each launch derives an exact core-owned runtime config with absolute cue paths after immutable verification and explicitly directs memory cards to the port's persistent `saves` directory, leaving the installed discs and base config unchanged.

On Windows x64, select the native 64-bit `chdman.exe` from your MAME installation.
Automatic discovery skips incompatible images such as 32-bit shims. A saved
or explicit tool path keeps its existing precedence and requires a valid selection.

GameCube source profiles accept the catalog-declared ISO/GCM and compressed RVZ/CISO/GCZ/WIA formats. Portcove validates the normalized ISO hash and records the original container hash separately. When a port needs an ISO in its managed runtime, the same locally supplied DolphinTool performs a transactional conversion. Discovery checks `PORTCOVE_DOLPHIN_TOOL`, `PATH`, Portcove's executable directory, `DOLPHIN_HOME`, launcher-provided `RETROBAT_ROOT` paths, common Unix locations, and the standard macOS app bundle. Missing tooling fails with structured setup details and never triggers a download.

File-set profiles take one directory or ZIP path. Every required top-level member is matched by its catalog filename allowlist and exact SHA-1, SHA-256, and/or CRC32 identity; missing members, duplicate alternatives, nested ZIP entries, and directory symlinks fail closed. The source record aggregates all member identities, records a ZIP container identity separately, and launch can transactionally stage each reviewed member to a separate managed destination. This keeps the CLI contract one-path-per-profile for external frontends even when a port requires a cartridge, disk, firmware, or arcade ROM set.

A reviewed single-disc PS1 port may request `psx-bin-cue` runtime materialization. Portcove uses the same registered CHD and local `chdman` trust boundary to create one cue sheet and split track BIN files in a staging directory, then swaps the complete directory into the managed release. A reviewed multi-disc profile may instead request `psx-raw-set`, which validates each filename-sorted CHD and transactionally writes numbered raw data tracks such as `disc-01.bin`. Managed recomp ports also retain one normalized cue sheet per single-track disc for runtime selection. A failed extraction leaves the prior runtime directory intact. Original CHDs remain the registered sources and are never modified.

### Disc-image unpacking

A reviewed port may unpack the player's own Xbox, Xbox 360, PlayStation 2 or PSP
disc image into the folder its runtime reads (`xdvdfs-directory` and
`iso9660-directory` materializations; see the [catalog contract](CATALOG.md#disc-image-unpacking)).
Portcove reads the image only; it does not decrypt or patch executables, and
Games-on-Demand/STFS containers, CSO/ZSO/DAX images and raw 2352-byte BIN/CUE are
not supported. A PS2 or PSP CHD is first expanded to a private ISO with the local
`chdman`, then handled like an ISO.

Fixed limits: an image of at most 16 GiB (and no more than the port's declared
bound), directory tables of at most 4 MiB, 131,072 entries, 32 folder levels, and
total expanded bytes no larger than the image. Free space must cover the expanded
size plus the larger of 64 MiB or one thirty-second of it.

Phases, in order: identify, plan, free-space check, extract (bytes completed of the
planned total), verify and activate. While `portcove exec PORT_ID` prepares such a
port, each phase is shown on stderr as player-readable progress ("Checking your disc
image", "Reading the disc contents", "Checking free space", "Unpacking game files"
with bytes completed, "Verifying game files", "Finishing game file setup") before
the game starts; the game's own streams are untouched, and a port that does not
unpack a disc prints nothing extra. The same phases are the stable operation-event ids `disc.identify`, `disc.plan`,
`disc.free-space`, `disc.extract` (unit `bytes`, `completed` and `total`, reported
when the whole percent changes) and `disc.verify`, `disc.activate`, followed by a
closing `launch` step once preparation is done, delivered by core to a caller of
`supervise_launch_observed`. Ports that do not unpack a disc emit none of them.

Desktop receives the same events. Its launch supervisor runs in a separate process,
so that process leaves the latest event in an ephemeral
`launch-requests/<request id>.progress.json` beside the request and response files
(reporting only, never a launch decision), and Desktop's launch observer relays each
newer event as the ordinary operation event for that launch, which the Activity view
shows as "Checking your disc image", "Reading the disc contents", "Checking free
space", "Unpacking game files" with bytes completed, "Verifying game files" and
"Finishing game file setup". The closing `launch` step replaces the last unpacking
step so it is not shown while the game runs.

The CLI offers no JSONL form of these events. `exec` rejects `--json` and `--jsonl`
because it inherits the game's streams, and no other command prepares a port for
launch (`launch show` and `launch recover` only report on or recover existing
sessions), so adding a JSONL command would only duplicate `exec`. Stable error codes (`failure.code` in structured errors) are
`disc_image_unsupported`, `disc_image_limit`, `disc_product_mismatch` (details
`found` and `expected`) and `disc_space_insufficient` (details `required_bytes` and
`available_bytes`). A wrong game is refused before any extraction, and a failure or
cancellation never reports success: the previous runtime directory is kept and
private staging is removed.

### Check registered files

Source integrity checks are local, network-free, and read-only:

```text
portcove --library <path> --json source inspect <profile-id>
portcove --library <path> --json source verify <profile-id>
portcove --library <path> --json source verify --all
```

To name the dump you selected, add a local No-Intro or Redump DAT file with
`dat add PATH`. `dat list` shows each saved DAT file, its ID and whether it
still matches the fingerprint saved when it was added; `dat remove DAT_ID`
forgets it without changing the file. `source inspect` then includes a
`dump_identification` with the matching DAT entries. DAT files only name
files: they never change which files a game accepts
([original game-file requirements](CATALOG.md#original-game-file-requirements)).

Verification reruns the source profile validation and compares the current content and storage identities with the baseline stored by `source add`. It never replaces that baseline, changes source bytes, or writes an activity row. A missing or changed file fails a single-profile command with the normal structured error and exit code. `--all` returns one failure-isolated outcome per registered profile; completing the batch returns exit code 0, so consumers inspect each outcome's `ok`, `result`, and `error` fields. An empty registry returns an empty successful batch.

`source remove <profile-id>` first returns or prints a preview containing the exact registered source, every catalog port that shares it, the currently installed dependents, and a confirmation token. Removal requires interactive confirmation or `--yes`; core rejects the token if the source identity or installed-dependent set changes before deletion. Only the reference is removed. Original source bytes and managed installs are never deleted.

### Relink moved game files

After moving a source yourself, review its new location without resetting its
content identity. Apply only the returned plan after checking the old and new
paths and matched content:

```text
portcove --library <path> --json source relink <profile-id> <new-path>
portcove --library <path> --json source relink <profile-id> <new-path> --apply --expected-plan <preview_sha256>
```

The preview validates the new path against the current catalog profile and the registered content hash and size; the old path may be offline. It returns the original record, validated replacement, and `preview_sha256` without changing either file or the registry. Apply takes the profile and dependent-port locks, revalidates the replacement, and rejects a stale plan if registration, catalog rules, location, or validated bytes changed. A different container is allowed only when its normalized content is identical. Settings → Game files → Update file location uses the same core operation. Registration, relinking, and removal fail with a conflict while a dependent port is running or another source writer holds the profile lock.

On Windows and Linux, selecting a converted disc for inspection or registration uses the same bounded immutable snapshot and positive decoder-tree closure as discovery. Explicit selection has no scan batch or hashing allowance; each original and decoded disc is limited to 2 GiB, and a selected PSX directory has a complete inventory bound of 16,384 top-level entries. Ordered sets retain one inventory and recheck every original after conversion before admission. A changed, incomplete or unavailable input cannot create a registration. Unknown decoder closure retains private evidence.

Selected file sets allow at most 512 MiB per member and 2 GiB in aggregate. File-set ZIPs also allow at most 2 GiB of container bytes, 4,096 entries and 16 MiB of metadata. Source ZIP verification uses a private temporary snapshot and needs corresponding temporary disk space. Limit failures and cancellation preserve original source bytes and registered baselines.

### Opt-in source discovery

Human output describes the searched scope, processing limits, scan issues and omitted issue count. An empty candidate list describes only inspected inputs; it does not prove that a matching file is absent or invalid. Candidates keep their content and stored-file hashes/sizes separate. The summary names the explicit registration command; discovery never registers, installs or launches a game. JSON and JSONL retain the existing exact report fields.

```powershell
portcove --json source discover --root D:\Sources --profile minish-cap-gba --profile super-smash-bros-64
portcove --json source add <profile-id> <candidate-path> --expected-sha256 <candidate-sha256>
```

Discovery requires explicit roots and source profiles. It never registers a match automatically. Like saved-folder scans, one-off discovery refuses roots inside the selected Portcove library or its registered managed output and visibly skips those owned subtrees within a broader root before charging scan budgets. Explicit manual inspection and reviewed source registration retain their own validation paths. Defaults are 10,000 examined entries, six nested directory levels, 2 GiB per file, 16 GiB of hashing per saved batch, and 64 combined exact matches and preliminary selections. The corresponding `--max-entries`, `--max-depth`, `--max-file-bytes`, `--max-hash-bytes`, and `--max-candidates` flags can narrow these limits; core also enforces hard ceilings. The report identifies searched scope, validated candidates, hashed bytes, reached limits, and bounded per-path issues. A partial search is not evidence that every file was considered.

Exact-hash original-file, cartridge-ZIP and complete schema-2 directory/ZIP-file-set profiles participate automatically. Directory sets use the shared inspector: every required member must resolve uniquely within one completely examined directory and match one coherent variant. Member hash work shares the request-wide budget with ordinary files; raw observations are reused without sharing admission. File-set ZIPs use the same exact matcher with unique safe top-level members, bounded entry inventory and expanded member sizes, and budgeted/cancellable member plus container hashing. Their facts are shared across file-set profiles without sharing admission; missing or ambiguous member inventories consume no hashing budget. Exact schema-2 uncompressed GameCube ISO/GCM sources use the same disc matcher and bounded raw-file reader, sharing one byte observation across applicable profiles. Exact STFS LIVE compound sources, including extensionless packages, use a bounded four-byte eligibility probe, one raw hashing pass shared across applicable profiles, and the structural and hash-tree validator only after an exact compound digest match. Content-identified STFS profiles also probe PIRS packages and always run that validator, then match the verified header title ID, content type and member digests. Probe, hashing and validation use one open handle with location, object and metadata checks; structural validation adds bounded reads beyond reported hash bytes. Unrelated files are not hashed by this probe. Compressed GameCube and PSX CHD contracts participate through the shared schema-2 disc matcher. CISO uses a bounded sparse normalized stream. Tool-based GCZ/RVZ/WIA/CHD inspection requires an admitted decoder and verified process-tree closure; this route is available on Windows and on Linux kernels permitting the decoder-only user/PID namespace supervisor. Linux launch requires clone3 with an atomic namespace-init pidfd, private startup acknowledgement, and terminal waitid(P_PIDFD) closure; unavailable kernel capabilities fail inspection without falling back to a process-group proof. Other platforms report these inputs as uninspected and explain the required normalized/direct-selection route. Complete PSX sets require the full ordered directory inventory, every member and fresh original-byte verification; partial or mixed sets do not become exact candidates. Decoding uses private local snapshots and outputs, never writes to connected folders, and never registers a source. Missing tools, unsafe metadata, resource limits, changed bytes and unknown closure remain explicit failures, not known mismatches. ZIP-wrapped STFS is not accepted. Extract and select or scan the original LIVE package. Pinned-validator disc profiles also participate through read-only preliminary selection using the shared inspector. These results appear separately in optional `preliminary_selections` as full inspection records with structural admission and validator `not_run`; they are not exact matches or proof of compatibility. The `candidates` collection and progressive `source_candidate` events keep their exact-match meaning. Both result collections share the candidate allowance and byte observations. One-off discovery applies that allowance to the whole request; a saved-folder scan applies it to each batch, checked between files or folders (one file's several matches are kept together), so a full batch continues instead of ending the scan. A saved scan stores its matches as local, rebuildable rows in the library database (schema 54) written in the same transaction as each batch's snapshot; rows are evidence of what was found, never admission. The snapshot's `report.candidates` and `report.preliminary_selections` then hold only a preview: the first matches in stored order, exact matches first, at most 512 combined and 2 MiB. Its `matches` summary gives the `scan_id`, the `exact_matches` and `preliminary_selections` totals and whether the preview is complete; read every match with `source roots matches`. A scan-wide safety ceiling of 100,000 retained matches or 256 MiB of stored match records ends coverage as explicitly limited with the `candidates` limit, never as finished. A single match whose stored record would exceed 256 KiB is skipped and reported as an issue, and the scan goes on; select that file directly to use it. Desktop offers a deliberate current-location review that rechecks the selected bytes; discovery never invokes the pinned validator. Old reports omit the advisory collection and remain readable as an empty collection. Scan format 13 marks older coverage stale while retaining readable versions 1–12, whose matches stay inline in the report without a `matches` summary. Other source contracts still require manual selection. A reached processing limit remains partial coverage. One-off `source discover` starts anew. Saved `source roots scan` requests with the same recorded inputs and limits resume entry- or hash-limited work, including after process restart. Each batch replenishes the entry, hash and candidate allowances; reported hash bytes remain cumulative, including repeated inspection work. An unfinished file or directory file set is retried from fresh bytes in the existing bounded cursor. Previously emitted identical candidates are not repeated, and different source/profile/representation facts remain distinct. If one indivisible inspection cannot fit a fresh hash allowance, coverage remains explicitly limited with guidance rather than offering a no-progress retry. The scan-wide match ceiling, checkpoint-storage, metadata-work, depth, file-size and archive/path/symlink safety limits remain cumulative or unchanged. Cancellation preserves the last published checkpoint. Scan format 13 invalidates earlier continuation semantics without discarding readable historical reports.

Saved scan snapshots add optional `coverage` and opaque, internally validated `continuation` fields without changing API schema 57, request fields or discovery-report fields. Coverage reports cumulative batches, this batch's examined entries, re-listed entries, metadata checks, prior-batch file-set member rehashes, pending directories and whether continuation is available. Remaining entries are unknown until a frontier is exhausted without limits or issues; zero never promises coverage for unavailable or omitted inputs. Re-listing and metadata checks have a separate 100,000-work ceiling per batch. Continuations retain at most 16,384 observed paths and a conservative 4 MiB construction charge within the existing 8 MiB snapshot ceiling. After each validated batch the cursor keeps metadata only for the unfinished directory frontier and its listed entries; matches live in rows, so their number never counts against these bounds. The cursor also records the stored match count, bytes and a chained SHA-256 per match kind; resuming checks each kind's row count, contiguous order, batches and total bytes, and refuses the continuation (`restart_required`, prior report and rows preserved) when any row is missing, extra, out of order, resized or from another scan. A row edited without changing its size is not caught at resume; every match is re-verified from current bytes before it is used. A fresh scan replaces every earlier row; a continuation appends its batch after checking the earlier counts in the same transaction. A batch also ends, resumably, after a finished folder once the cursor passes half of either bound, so a large tree continues across batches; a single folder whose own entries exceed the bound remains terminal partial coverage; Reaching a continuation storage or work bound publishes the current report as terminal partial coverage, discards the cursor, and requires narrower folders for further progress. Prior file-set hashes are never persisted as admission authority: prior-batch members are rehashed against the current batch hash allowance when their directory completes.

Saved-folder scans keep a local, rebuildable observation cache in the library database (schema 53). After hashing a regular file or ZIP selection, the scan records its identity facts under an exact metadata key: the representation (the profile extension group and the file-size limit), the identity inspector version, and the file's kind, size, modified and created times plus a platform change identity (device, inode and change time on Unix; volume serial, 128-bit file identifier and NTFS change time on Windows). It records only when that key did not change while the file was hashed, and never on a platform or filesystem without a change identity. A later saved scan reuses those facts instead of hashing only when every part of the key matches; any difference, an unreadable row or a newer inspector version inspects the file again. Reused facts only decide which candidates to show: matching still runs against the current catalog, so an unrelated catalog edit rehashes nothing, and every candidate is re-verified from current bytes before registration or setup. When that verification disagrees, the file's saved facts are forgotten so the next scan inspects it again. Files listed in the same batch, including complete file-set members, may use saved facts; prior-batch file-set members are still rehashed. Coverage reports `observations_reused`, one per reused file identity and representation. At the end of each scan, up to 20,000 saved files (oldest first) are checked: rows for files that no longer exist in an available saved folder are forgotten, an unavailable folder keeps its rows, and removing a saved folder forgets its rows. The cache is best effort: a full or unreadable store, or an oversized fact such as a very long ZIP member name, only means the file is hashed again, never a failed scan. One-off `source discover` neither reads nor writes the cache.

Saved-folder records, catalog, limits, platform, output ownership, or recorded filesystem metadata changes refuse the continuation and preserve the prior report with `restart_required`; the next explicit scan starts fresh. Invalid cursor data follows the same refusal path. Snapshot publication compares the previous raw checkpoint, saved-root records and managed-output registry in one transaction, so concurrent writers cannot overwrite each other's progress. Metadata checks detect recorded changes to the unfinished frontier; a finished entry, matched or not, that changes later is seen by the next scan, as after a completed scan, and a recorded match from an earlier batch is not rechecked by the continuation. Neither continuation, recorded matches nor snapshot readback proves current file bytes; accepting a candidate still revalidates it through the normal source path. Symlinks and entries outside the selected canonical roots are skipped. Equal profile contracts share hashing; both normalized ZIP payload and original container bytes count toward the budget. Accepting a candidate with `--expected-sha256` checks the current profile and reviewed content under the normal source locks before registration. Settings → Sources → Find source files exposes the same search, cancellation, and explicit acceptance.

## Cancel work safely

### Cancellation

```text
portcove --json activity
portcove --json cancel <activity-uuid>
```

The activity feed always includes current and actionable rows independently of
the requested terminal-history limit. Consumers must use its completeness fields
instead of treating absence from bounded terminal history as proof that no work
exists. An active cancellable activity reports `cancellation.phase` (`preparing`
or `finishing`) and `cancellation.requested`. `cancel` accepts only a running
preparation and returns request acknowledgement. Wait for the operation or ledger
to report its terminal outcome. A completed cancellation has status/error code
`cancelled`, a schema-2 finished event with `result: cancelled`, and exit code 130
for the cancelled command. A late request returns `conflict`; it cannot interrupt
publication. Existing failure-isolated batch commands still return per-port
outcomes, which must be inspected individually.

Ctrl-C requests cancellation of this CLI command's current and queued source discovery, release checks, install, update, ensure, or reconciliation work, then keeps waiting. Unix SIGTERM uses the same path. Another client's operations are unaffected. Downloads and hashing stop cooperatively; extraction, conversion, or compilation may need to finish their current preparation step. Repeated signals do not force an unsafe publication interruption. If requesting cancellation fails, the signal warning uses the core human summary without raw error messages, local paths or technical context, and keeps waiting for a safe terminal result; it does not report the operation as stopped. Restore, library transfer, migration, and game supervision retain their existing recovery/lifetime behavior. Desktop game details and activity history offer the same core cancellation request; source search also keeps its own Cancel search control inside its dialog.

## Select a library

### Library selection

```text
portcove --json library show
portcove --json library set <existing-directory>
portcove --json library reset
```

Library selection uses `--library` or `PORTCOVE_LIBRARY` for one invocation, then the saved host preference, then the platform default. `library show` reports the resolved root and `invocation`, `saved`, or `platform_default` provenance without opening a library. An explicit invocation remains available when saved preferences are malformed or from a future format.

`library set` accepts an existing empty directory or a recognizable Portcove library, canonicalizes it, and publishes only the host preference. It rejects missing paths, files, symlinks, filesystem roots, unrelated nonempty directories, and a choice that would place preferences inside the library. It does not move or initialize the selected directory. `library reset` replaces damaged or unsupported preferences with format 1 and restores platform-default selection without opening that library. The desktop clears only the library preference when opening the platform default from a valid document; a damaged or future-format document requires the explicit full reset. A live desktop switch first drops adapter-owned handles and refuses while an already-dispatched operation still holds the old library; successful switches remount UI data against a new library generation.

The preference document lives in Portcove's platform configuration directory, outside movable library data and credential storage. `PORTCOVE_PREFERENCES` may select an alternate absolute preference file for portable/test hosts; it does not change library precedence or make a relative path valid.

### Library identity

```text
portcove --library <path> --json library identity
```

This opens the resolved library through normal core initialization and returns
`library.identity` with `data: {"id": "<opaque-library-id>", "root": "<effective-path>"}`.
A new library is initialized if needed; use `library show` for selection inspection
without opening it. A completed managed move redirects an old root to the effective
location. Both locations report the same ID. Malformed, future or recovery-gated
libraries report the existing structured errors instead of manufacturing an ID.

Treat `id` as an opaque, case-sensitive string and `root` as a canonical current
location. Windows paths may use the extended-length prefix.
Refresh, game update, rollback and managed library moves do not create a new library
identity. A supported metadata/content import preserves the destination's own
identity (creating one for a new destination), while preserving exported installation
IDs. It never replaces that ID with the source library's ID. A raw SQLite copy is a
replica with the same ID, not a supported way to create an independent library.
The ID is neither a credential nor proof of ownership, artifact integrity or qualification.

Use the library ID plus catalog `port_id` as a library entry key. Installation IDs
identify retained versions within that library; update creates a new installation,
while activation/rollback changes pointers among retained IDs. Use `(library ID,
installation ID)` when tracking installations across libraries and imports. Never
use titles, display versions, array order or mutable paths as identity. The library
ID does not replace operation/session IDs or the Desktop generation used to reject
stale requests. Tauri's `get_library_identity(generation)` reads the same core record
under the current generation and lease; Desktop continues to call core directly.

### Local artwork

```text
portcove --json artwork show <port-id> --slot cover
portcove --json artwork import <port-id> <image.png> --slot cover --expected-revision <revision>
portcove --json artwork suppress <port-id> --slot cover --expected-revision <revision>
portcove --json artwork unhide <port-id> --slot cover --expected-revision <revision>
portcove --json artwork reset <port-id> --slot cover --expected-revision <revision>
portcove --json artwork clear-cache
portcove --json artwork unused
portcove --json --non-interactive artwork remove-unused <asset-sha256> --yes
```

Slots are `cover` (default), `detail`, `landscape` and `logo`. Each slot has
its own selection. Steam uses the separate `landscape` wide cover as its library
capsule. Use `--slot logo` to import or reset a local logo. A library export with
a logo choice or reset revision requires metadata schema 14.
Read the current choice revision before changing it. Omitted `--expected-revision` captures
the current revision at command execution; interactive clients should pass their
reviewed revision so stale selections fail explicitly. Suppression requires an
explicit revision. It hides the selected and automatic artwork for that port and
slot and keeps the selected image and framing stored while hidden. `unhide` shows
that same selection again, or automatic artwork when nothing was selected.
Choosing a new image also shows the role. Reset returns the slot to automatic
artwork. All of them retain copied originals.
Removal requires an unused asset and explicit confirmation. External source
images are never removed.

Core copies static PNG/JPEG images into library-owned storage, preserves the first
filename/import time for deduplicated content and reports `available`, `unavailable`
or `fallback`. The additive schema-49 `resolved_source` field identifies the source
core resolved before a client transports or renders it, while `generated_fallback`
supplies a deterministic identity, style version, initials and palette for every slot.
Available local imports resolve first. A missing/changed import retains the explicit
choice and local provenance while core resolves the generated fallback; restoration
resolves the same local asset again. A client that cannot safely transport or decode a
resolved local preview displays the generated fallback and must disclose that actual
rendered source without changing the durable choice. The generated fallback uses no external image asset. Local hashes
describe integrity, not rights or authenticity; copyright permission for imports
remains unknown. Artwork errors do not block normal catalog or game lifecycle operations.
The [architecture limits](ARCHITECTURE.md#local-artwork-ownership) apply to both
encoded input and decoding. Clear-cache removes disposable derived thumbnails
and fetched catalog-default JPEG originals, which are rebuilt when requested by
a client. A reviewed catalog cover can resolve
as the default for a mapped cover slot through the fixed IGDB image CDN path.
The CLI does not search IGDB through these local-choice commands.

API 67 also advertises optional `artwork_handoff_schema` (currently 4),
`artwork.handoff` and `artwork.handoff-bytes`. These read-only destination observations export
semantic role, exact library/port/choice revision, accepted source provenance and
availability; the bytes route additionally requires the observed library ID,
revision and asset digest. Validated durable local Cover originals provide
portrait bytes, a Detail original displayed wider than tall provides hero-banner
bytes, and a Landscape original displayed wider than tall provides landscape-cover
bytes. Catalog defaults and a non-wide Detail or Landscape image remain explicitly
unavailable, without provider requests or disposable-cache export.
See the [destination contract](INTEGRATION-AUTHOR.md#destination-artwork-handoff)
for commands, strict schemas, byte validation and destination preview obligations.

### SteamGridDB artwork suggestions

```text
portcove artwork steamgriddb set-key
portcove --json --non-interactive artwork steamgriddb set-key --stdin
portcove --json artwork steamgriddb status
portcove --json artwork steamgriddb search "<game name>"
portcove --json artwork steamgriddb candidates <game-id> --role portrait-cover [--page <n>]
portcove --json artwork steamgriddb choose <port-id> --slot cover --game <game-id> --candidate <image-id> --expected-revision <revision>
portcove --json artwork steamgriddb check-listings
portcove --json artwork steamgriddb clear-key
```

SteamGridDB lookups use only your own API key, created at
steamgriddb.com/profile/preferences/api. Portcove ships no key. `set-key` prompts
without echo, or reads standard input with `--stdin`. `--non-interactive` requires
`--stdin`, and the key is never accepted as an argument or environment variable.
Core keeps the key in this host's secure credential store and sends it only to the
fixed SteamGridDB API origin. `status`, `set-key` and `clear-key` return only
`configured`; the key is never shown.

`search` returns up to 50 matching games. `candidates` returns one provider page of
up to 50 static PNG or JPEG images (`--page`, starting at 0; an empty page ends the
listing) for `portrait-cover`, `landscape-cover` or `hero-banner`. Use `--role logo`
for static PNG logos. Each result includes its CDN URL, size, style and artist
credit. Both are suggestions: they choose
no artwork, establish no game identity, download no image bytes and write nothing
to Steam. Results flagged as adult, humor or epilepsy-risk are excluded. A missing
key or a rejected key is a usage error, and a missing game is not-found. Rate
limiting reports `retry_after_seconds` when SteamGridDB provides it, and an
unavailable service is a network error. Malformed responses fail verification.
`choose` copies one listed image into your library for a port's `cover` (portrait
images), `detail` (hero images), `landscape` (wide grid images) or `logo` slot
and returns `artwork_state`. Core looks the image
up again with your key, downloads it from SteamGridDB's image server without your key,
and keeps it only if it decodes as a static PNG or JPEG matching its listed type and
size. The artist credit is stored with the copy and shown in `artwork_state.attribution`
and in the destination handoff for its supported artwork. Logo stays in the
library. Core finds the chosen image by its ID across listing pages, so an image
that moved to a later page is still confirmed. An image missing from the game's
complete listing is not-found; if the listing is too long to finish confirming,
the result is a state error asking you to list the images again. A changed choice
revision is a conflict; in all of these cases the current
artwork is kept. The copy is library artwork like a local import: `reset` returns to
the default and `remove-unused` deletes it once nothing selects it. Library exports
that contain chosen SteamGridDB images use metadata schema 8, and schema 10 once a
check has confirmed a withdrawal. Exports with Logo choices or provider records
use metadata schema 14.
See [the provider client limits](ARCHITECTURE.md#local-artwork-ownership).

`check-listings` checks, with your key, whether SteamGridDB still lists each
SteamGridDB image in your library, records what it finds beside each image's credit,
and returns `steamgriddb_listing_report`. A check can remove Portcove's copy of an
image SteamGridDB no longer lists, but only after a second signal confirms the first
absence (see below); every choice and credit is kept, nothing changes in Steam, and
no artwork lock is held while it waits on the network. Each stored image is checked against its game's listing for the same
role collection, stored size (when it is a size Portcove offers for the role) and
format, with adult, humor and epilepsy flags set to `any`, so a re-tagged image or a
later Portcove filter change never reads as missing. An image seen on any listing page
that echoes the request is `listed`. It is `not_listed` only when every page echoes
the requested `page` and `limit`, carries `data` and the same `total`, every entry has
a readable ID, and the unique IDs seen equal `total`. A narrowed listing with no images
at all is checked again without the size and format filters; when that listing is
also empty the result is `unknown` with `empty_listing`. Anything else is `unknown`
with a `reason`: `incomplete_listing`, `too_many_images` (more than 1,000),
`game_not_found` (only a first-page 404; never read as a withdrawal), `empty_listing`,
`request_limit`, `check_stopped`, `unavailable` or `invalid_response`. For
`not_listed`, `game_not_found` and `empty_listing` images, `source` reports what the
image server answers for the stored URL without your key: `served`, `gone` (404 or 410) or `unknown`; it is `not_checked` otherwise. `attempted` says whether this run
reached a conclusion for the image's listing, and `listing_total` is the `total`
SteamGridDB reported.

One check makes at most 120 SteamGridDB API requests and 60 image-server requests,
spaced 250 ms apart, and stops after three minutes. It starts with the images checked
longest ago, so a large library is covered across runs. A rate limit, a rejected key,
two unreachable listings in a row, the time limit or cancellation end the check,
reported in `stopped` as `rate_limited`, `key_rejected`, `unavailable`, `time_limit` or
`cancelled`; results already read are kept and the rest are `check_stopped`. Only one
check runs at a time in a library.

Results for attempted images are recorded in one transaction. A choice or removal
made while the check ran always wins, and choosing an image again marks it listed.
`not_listed_since` is the first time a verified listing lacked the image; it is kept
across later absences and unknown results and cleared only when the image is seen
listed again. `recorded` is false when the check was cancelled or recording failed,
in which case the results are shown but not kept. `artwork_state.provider_listing`
shows the recorded evidence for the selected image. Library moves keep this evidence;
library exports and imports do not carry it. A library with no SteamGridDB images
makes no request and needs no key.

A `not_listed` result is confirmed as a withdrawal when the image server answers
`gone` in the same check, or when a later check at least 24 hours after the first
absence still finds it `not_listed`, by both Portcove's clock and SteamGridDB's own
`Date`. An `unknown` result, a `gone` answer from an earlier check, or a missing date
never confirms one, and an image seen listed again clears it. When every SteamGridDB
credit behind an image is confirmed and you never imported the same image yourself,
Portcove removes its copy: the original and thumbnail are deleted, the slot shows the
generated fallback with a reason, and the choice, its revision and the credit stay.
`artwork_state.evicted_at` says when, and each `provider_listing` entry shows
`withdrawn_at` and `withdrawal_signal`. Choosing the image again downloads it again and
restores the copy. A copy you imported yourself is kept and only marked withdrawn.

Each image's `effect` is what this check changed: `none`, `withdrawn` (confirmed,
copy kept), `removed` (confirmed and the copy is removed) or `listed_again`. Its
`withdrawn_at` and `evicted_at` show the library's state after the check, so an image
confirmed or removed earlier reads as such. A check never confirms a withdrawal while
the computer's clock reads before 2020 or after 2199. `skipped` counts results that
could not be written and stay unrecorded. One check deletes at most 32 copies:
`removed` counts deletions that finished, `removal_deferred` those left for the next
check, export or move, and `removal_failed` those another program kept open. A
removed copy is never shown or handed to Steam, even while its file waits for
deletion. Library export and move finish any pending removals first, and stop with
a next step if a removed copy still cannot be deleted. Exports record withdrawals
and removed copies under metadata schema 10 and do not carry removed originals.

## Export and restore a library

### Library metadata

Format 3 includes local artwork choices and copied-image identities. Include the
`artwork` tree when copying the separate payload backup; `artwork-cache` contains
disposable derived thumbnails and fetched catalog-default JPEG originals and is
excluded. Formats 1 and 2 remain importable
without artwork. Clients that do not understand format 3 must reject it; SQLite
schema 24 also prevents older clients from writing the upgraded library. Per-game
saved-data backups keep their existing scope.

```text
portcove --library <path> --json library export
portcove --library <path> --json library export --output <new-file.json>
```

Export reads one consistent SQLite snapshot. The metadata records source
references, managed version identities, and which versions are active, previous,
or staged. It also records per-port preferences and successful launches.
Format 17 carries local mod website choices, hidden source IDs, and exact hidden
Thunderstore communities. Metadata import and verified recovery restore those
choices to the same port, including choices whose source is temporarily absent.
The choices grant no permission to install mods. Earlier exports remain
importable. To carry current mod source choices, create a new export or bundle.

The metadata lists separate folders for application versions, user data, Source
Inbox, backups, toolchains, and local artwork. The file contains none of those
folders' contents or any credentials. Portcove can rebuild the `runtime-sources`
cache from a registered source. Metadata, import, move, and backup exclude it.

Export stores installation paths relative to the library root. If a registered
installation path is outside the root, export refuses. If you store managed
folders on another drive, follow the
[manual recovery copy instructions](UPGRADING.md#before-upgrading).
Source references keep their original paths and identities. You can still
import Alpha 1 format-1 metadata without a Source Inbox root.

If you omit `--output`, the CLI returns the document in its normal response.
If you pass `--output`, Core writes raw metadata to a new file. It returns
the path, size in bytes, and SHA-256. An existing file prevents export to that
path. In Desktop, use **Settings → Library and storage → Recovery copies and
library location → Prepare a recovery copy → Export library information**.
The native save dialog exports the same metadata.

### Library imports and recovery

`library import --help` identifies the metadata file separately from the payload
folder, explains the new-or-empty `--library` destination and shows the read-only
review route. `--expected-plan` is the exact plan SHA-256 from that review;
changed metadata or payloads require a new review. Recovery help explicitly uses
`--library <destination>`: resume preserves the input backup, while abort retains
the copied files and leaves the incomplete destination closed.

#### Preconditions and review

Use a trusted metadata export and its separately copied content roots. Format 3
includes `versions`, `user`, `source-inbox`, `backups`, `toolchains` and `artwork`;
follow the selected export's content-root inventory for older formats. The
metadata file alone cannot restore these bytes. Select a new or empty destination
explicitly; import does not merge an existing library.

```text
portcove --library <new-or-empty-root> --json library import <metadata.json> <copied-library-folder>
```

Review reads only the explicitly selected metadata and content, checks capacity
and portable paths, and rejects existing application/source/settings/history
state. Examine the reported destination, content inventory and plan fingerprint.

#### Apply the reviewed import

Only after reviewing that exact plan, repeat the same inputs with both flags:

```text
portcove --library <new-or-empty-root> --json library import <metadata.json> <copied-library-folder> --apply --expected-plan <plan-sha256>
```

Apply requires both flags, recomputes the plan, acquires exclusive library access,
copies without replacing existing files, restores metadata transactionally, and
verifies the copied manifests against current platform executable and persistence
rules. Active, previous, and staged identity and source references survive the
round trip. Import does not copy input SQLite, credentials, HTTP caches, or logs.
Metadata JSON is written and read as a stream with no fixed size ceiling; each
profile, revision and retained-build reference keeps its own byte bound. Because
import still decodes the whole document at once, Portcove admits a document only
up to 1/32 of the computer's physical memory and refuses a larger one before
reading it (`unsupported`, no changes, with `document_bytes` and
`admission_budget_bytes`). Export uses the same metadata admission limit as
import on a computer with unchanged physical memory. A computer with less
memory can refuse a document exported on another computer. A chunked format
that removes this dependency on memory is a separate follow-up. The recovery
journal that carries the reviewed plan and content inventory has no size
ceiling either and is read as a stream, so import and move recovery work at any
size the library reaches. Source
references remain subject to normal validation and relinking. If interrupted,
use the [destination-specific recovery route](#recover-an-interrupted-transfer).

## Move a library

### Library moves and recovery

`library move --help` explains the new destination beneath an existing parent,
the read-only review route and its plan SHA-256 binding. Apply retains the
original as a recovery copy. Recovery help uses `--library <original>` rather
than the destination; abort refuses after authority publication and retains
copied files. Help describes these existing Core semantics without granting an
unreviewed move or changing the machine contract.

#### Preconditions and review

The destination must be a new directory beneath an existing parent. Complete
launch/lifecycle recovery and close other Portcove clients before applying;
every open handle holds a library lease. Review the original and destination:

```text
portcove --library <original> --json library move <new-directory>
```

Review is read-only. The plan identifies the managed content categories, source
references, required working space, and available capacity. It rejects symlinks,
special entries, case-insensitive collisions, and paths outside the conservative
portable ASCII filename policy. Source references stay at their original paths.
Settings → Library → Move library uses the same plan and core operation while
releasing its own cached handles.

#### Apply the reviewed move

Repeat the same inputs with the complete fingerprint from that review:

```text
portcove --library <original> --json library move <new-directory> --apply --expected-plan <plan-sha256>
```

Apply recomputes the reviewed fingerprint, copies with no overwrite, verifies
file inventories, metadata, SQLite integrity and immutable installation manifests,
then switches authority. The original directory is retained as a recovery copy.
Opening that old path subsequently follows the verified relocation, so configured
paths survive an ordinary move. For disk removal or machine migration, configure
the new root directly. Metadata export alone is not a payload backup or import.

Human move review shows the original and destination paths, copied file/folder counts by managed content category, working-space requirement and available capacity, source-reference preservation, and the complete review SHA-256. It states that review has not applied a move and gives the existing `--apply --expected-plan` next step. Completed apply/resume output identifies the actual active library and retained original. An aborted move reports that the move is not completed, the original remains active, and copied destination files remain in place; another move needs a new destination. Resuming an already aborted transfer is refused. JSON/JSONL, schemas and Core review/recovery rules are unchanged.

## Recover an interrupted transfer

Read the reported operation and location before selecting a recovery command.
An import is recovered through its **destination**; a move is recovered through
its **original** directory. `doctor` or `status` is observation, not an implicit
resume, abort or cleanup operation. Never remove authority markers or copied
files to make an interrupted destination appear empty.

| Transfer | Continue the existing operation                                 | Stop within the supported boundary                             |
| -------- | --------------------------------------------------------------- | -------------------------------------------------------------- |
| Import   | `portcove --library <destination> --json library resume-import` | `portcove --library <destination> --json library abort-import` |
| Move     | `portcove --library <original> --json library resume-move`      | `portcove --library <original> --json library abort-move`      |

### Interrupted import

An interrupted import reports `details.import_destination` and `recovery_action: resume_library_import`. Unpublished copies remain closed until recovery succeeds. Resume after publication preserves new destination saves and works with the old backup offline. Abort retains every copied file and keeps the incomplete destination closed; choose a different empty destination for another import. Settings → Library → Import library exposes review, native confirmation, and recovery for the currently configured empty library. This is a trusted local-backup restore, not a merge operation or proof of third-party backup authenticity.

### Interrupted move

An interrupted move blocks normal use until `resume-move` finishes or `abort-move` reactivates an unpublished original. Pass the original directory, including when normal opening is blocked. Abort never deletes copied files, and it refuses once authority publication has begun. An unmarked destination with ambiguous database state is retained for inspection. Startup and the move dialog expose these same recovery actions. Recovery after activation preserves any new destination saves. Do not manually remove authority markers to bypass these checks.

## Manage games and inspect outcomes

### Idempotent automation

```text
portcove --library <path> --json --non-interactive ensure <port-id> [--channel stable|preview|rolling] [--source <path>]
portcove --library <path> --json status [port-id]
portcove --library <path> --json check <port-id>
portcove --library <path> --json check --all
portcove --library <path> --jsonl reconcile <port-id>
portcove --library <path> --jsonl reconcile --all
portcove --library <path> --jsonl update --all [--stage]
portcove --library <path> --json verify <port-id>
portcove --library <path> --json activate <port-id>
portcove --library <path> exec <port-id> [--disc <n>] -- <game arguments...>
```

Saving a per-port update policy (`policy set`) persists the setting only; it does
not check releases, download, stage or activate anything. `reconcile` explicitly
executes the saved policy. Single-port `update --stage` and staged `activate`
remain explicit separate actions. Desktop likewise saves settings separately,
reviews the exact game release and stage/activate action before execution, and
allows exact staged activation without contacting upstream. A stale release,
source registration, destination, definition, retained state or chosen action
requires a new review. The exported `game_update_plan` schema describes this
core-owned review contract. Its optional `release_notes` field is informational
upstream text read from cached release lists, outside the review digest; see
[update review release notes](ARCHITECTURE.md#update-review-release-notes). The desktop's Install action activates the requested
installation; a saved Stage preference cannot silently turn that action into
staging. These are game-update operations, separate from the signed Portcove
application updater.

#### Game updates and review

Human task wording follows the [glossary](../GLOSSARY.md) and
[content-design guidance](CONTENT-DESIGN.md). **Check installed files** (`verify`)
compares the full recorded installation manifest; its report names that scope
and the actual checked-file count. Launch-critical checks are separate.
**Unrecognized files** are files the installation did not ship that are not
programs, scripts, libraries or links. The report lists them apart from its
findings; JSON reports them as `unknown_file_count` and up to 64
`unknown_files` paths, and `valid` stays false while any remain
([#5359](https://github.com/boburning/portcove/issues/5359)). The removal review lists them the
same way before consent, and backup lists add them to the file count as
`unrecognized`; JSON reports `unknown_file_count` on both.
**Update saved for later** names a retained staged version, and `activate` applies
that version. A **saved-data backup** covers its declared player files, which can
include more than progress saves; it is separate from original game files,
installed versions and a metadata export. These labels change neither command
names nor the versioned JSON/JSONL fields.

`ensure` returns the active installation when one exists and installs otherwise. `check` is read-only and resolves the latest checksum-qualified release for the selected channel. Stable selection excludes prereleases; beta selects the newer of the latest eligible prerelease and the latest eligible stable release, comparing the tags' numeric versions (two to four parts with the first below 1000; a prerelease's version before its suffix) and falling back to the provider's newest-first order when either tag has none, such as a date or build-number tag; rolling selects only its exact configured tag. "Latest" within each kind is the provider's newest-first order. An update is offered when the selected release differs from the installed one. GitHub and GitLab use this same core rule. `check --all` uses the core batch path, runs at most four provider resolutions concurrently, preserves catalog order in its outcomes, and does not retry a rate-limited item implicitly. It starts with the least recently checked or attempted ports. A port a provider request limit stopped is not checked: its outcome has `ok: false` and a `deferred` object (`resets_at` in Unix seconds when known, and `reset_reported`, false when Portcove estimated it), its update state stays unknown, and the next `check --all` starts with it. The human summary counts those ports separately. `reconcile` applies the stored policy: `notify` reports an available release without mutation, `stage` prepares or keeps the eligible version for later without switching versions, downloading only when needed, and `automatic` installs and activates it. Repeated runs reuse the matching staged version, and an automatic run promotes it transactionally. `activate` explicitly promotes the one staged version and preserves the deactivated version as the rollback target.

Destructive or copying operations require `--yes` under `--non-interactive`; after confirmation, core issues a five-minute, one-use authorization bound to the action, target, and reviewed state and consumes it only under the operation lock. Adoption prints a content-hashed copy plan and every skipped symlink or special entry before confirmation.

Desktop's separate immutable acquisition API returns a typed archive identity,
not an installed version. It can transfer and verify bytes while the current
verified managed runtime runs. A later Prepare for later or Apply obtains a fresh
`game_update_plan` and consent under the normal exclusive mutation lock; acquired
archives never imply staged or active state. The existing CLI `update --stage`,
`reconcile`, and `activate` contracts are unchanged. Acquisition interruptions
remain explicit attention-required records with an exact-ID private-archive
discard route; they never automatically prepare or activate on restart. The
[Core acquisition contract](ARCHITECTURE.md#immutable-game-update-acquisition)
owns retention, concurrency and recovery bounds.

#### Launch and retained observation

`exec` is intentionally network-free and GUI-free: it resolves the active executable, working directory, source reference, adapter arguments, and Portcove environment, then inherits standard input/output/error. Because the launched game owns those streams and its process exit code, `exec` rejects `--json` and `--jsonl` with a structured usage error before starting a child; external frontends should use machine mode for management and plain `exec` for launch.

A registered source is rehashed against its stored baseline before install, update, or launch and receives one final identity check after adapter preparation before a child can start. Managed PS1 builds likewise recheck storage bytes around disc materialization and BIOS use. Unmigrated upstream-managed setup records the staged source identity and, after successful validation, replaces the install manifest with one that covers the generated application data before launch. A changed source reruns setup; a partial setup or manifest registration failure starts no child. An unregistered source remains optional at launch for ports whose generated data is already complete. Adapter arguments are prepended to arguments after `--`; persistent catalog paths are restored before launch and collected from the exact launched version after the child exits. Narrow `runtime_mutable_paths` remain disposable runtime output and are excluded from both immutable verification and backup collection.

A port may transactionally materialize a catalog-declared runtime source through N64 normalization, bounded copy/ZIP extraction, GameCube ISO conversion, PS1 CHD expansion, or PS2 ISO/CHD normalization. A schema-2 source marker binds reuse to the current storage SHA-256 and size, so changing bytes at the same path, size, and timestamp forces restaging.

`exec` forwards arguments after `--` literally only to native executables. A cataloged Windows `.bat` or `.cmd` launcher crosses an implicit `cmd.exe` boundary, so Portcove rejects caller-supplied arguments for that launch kind and permits only fixed catalog arguments that pass the batch metacharacter policy. The same core process policy removes GitHub and credential-shaped environment variables from games and every third-party setup, validation, conversion, and builder process while retaining the reviewed host/session variables required for graphics, audio, locale, profile paths, Steam/Proton, Wine, and executable discovery. Native games run in a supervised process group. Ctrl-C, plus SIGTERM on Unix, is forwarded to that group; the CLI keeps supervising until the child exits and exact-install save collection finishes.

`exec --disc N` starts disc N (1-based) of a Portcove-managed multi-disc PS1
installation whose definition declares a reviewed launch disc choice. Core
takes the disc count from the installation's retained contract and reports it
as `readiness.selectable_discs` in `status`; that field is absent for every
other route. Core records the choice as the game's own `[disc] selected`
setting just before the start, so it also becomes the game's saved disc and its
save states are kept for that disc, even if the start then fails. No argument
is added for the game. It refuses an out-of-range number (`usage`), another
route or external registration (`unsupported`), a missing materialized disc or
settings it cannot edit exactly (`launch`), a linked settings path (`conflict`)
and a settings file that is not a regular file of at most 256 KiB
(`verification`). Without `--disc` the game starts its saved disc.

External launchers can supply a fresh UUID before starting the raw-stream CLI and
observe it from another process:

```text
portcove --library <path> exec <port-id> --request-id <fresh-uuid> -- <game arguments...>
portcove --library <path> --json launch show <uuid>
```

Omitting `--request-id` preserves generated-ID behavior. CLI UUID arguments are
normalized to the canonical lowercase form; core still validates, locks and rejects
reused retained request identities. A retry needs a new explicit launch decision and UUID.
`launch.show` returns the core session or `null` if absent or expired. It opens the
selected library through normal initialization/relocation gates but does not start,
cancel, recover or otherwise advance lifecycle work. It requires no network or GUI.
The latest 1,000 terminal launch sessions remain readable alongside active sessions.

A record identifies the exact port, installation, supervisor and child. `phase` is
`preparing`, `spawning`, `running`, `collecting` or `recovering`; it describes the
last recorded phase, even after termination. `outcome` is null while unresolved and
`succeeded`, `failed` or `cancelled` when terminal; `exit_code` and `finished_at`
carry the retained result. A `failed` session may also carry `exit_explanation`
(`table_version`, `key`, `raw_code`, `explanation`, `next_action`), derived from
`exit_code` by a versioned Core table and never stored. Explanations say "most likely"
and are not proof of cause; an unmapped non-zero code gets the generic key
`unexplained_exit` with no invented cause, and succeeded, cancelled and unfinished
sessions omit the field. When the key is `dll_not_found` or `dll_init_failed` and
the session's installation is still current, `launch show` and `launch recover`
also carry `runtime_prerequisites`, the
[runtime report](#microsoft-runtimes-a-game-needs) for that installation. `exec` itself stays a raw stream with no JSON result;
its process exit status is unchanged. `started_at` is request acceptance, not a precise game-start
timestamp. `child_pid`/`child_identity` are recorded only after child
creation; they are observations, never authorization for a client to signal a PID.
A running snapshot can become stale immediately. Poll at a bounded interval and stop
on a terminal outcome; never equate CLI process creation, a missing record, lost raw
output, an unknown enum or a stopped wrapper with success. A failure before session
creation can leave no session; retain the CLI error and inspect durable activity or
recovery guidance. Use existing `cancel <id>` semantics where cancellation is still
supported; game signals and post-exit save collection stay with the supervisor.

Status objects include additive `readiness`, `last_launched_at`, `successful_launches`, and `last_update_check` fields. Readiness separates one-time upstream setup from the current game-source and BIOS states: `unregistered`, `current`, `missing`, `unreadable`, `changed`, or `not_checked`. Installed requirements are hashed against their registered storage baseline; uninstalled registrations use `not_checked` so catalog browsing does not imply a current-byte check. `current` means unchanged since registration, not that an informational or extension-only profile gained exact-revision evidence. Missing, unreadable, and changed requirements block launch and route Continue to setup. Install and launch still repeat the full catalog validation at their final use boundary. Launch history advances only after a child process exits successfully; a failed start, crash, or non-zero exit never becomes a Continue candidate. Both the CLI and desktop write the same SQLite record, so external frontends can use these fields without scraping GUI state.

When a registered source is under an unavailable saved folder, readiness identifies
that folder so the player can reconnect it. On Windows this works when the saved
folder and source use equivalent ordinary and canonical path spellings.

`last_update_check` contains the timestamped successful `UpdateCheck` most recently produced by `check`, `update`, or `reconcile`. It survives process and desktop restarts. Consumers should display it as current only when its channel equals the status channel and its `installed_version` equals the active version; Portcove's GUI applies both guards so activating a release or changing channels cannot leave a stale update badge. A failed network or release check does not overwrite the last successful snapshot, and its error remains available through the command result and applicable activity record.

An additive optional `last_update_check.check.upstream_activity` carries the repository facts the GitHub provider reported while selecting that release: `repository` (the `owner/name` observed), `archived`, optional `last_change_at` (latest push, Unix seconds) and `observed_at`. Facts read before a later failure, such as an accepted release that is no longer published, stay with the preserved-location fallback. It is a maintenance observation, not a catalog declaration, and grants or revokes no update, install or catalog authority. A check that did not read the repository, such as applying a reviewed game update, keeps the previous observation and its original `observed_at` only while the port's catalog definition still names that GitHub repository; another repository or provider drops it, and Desktop applies the same rule. Absence means unknown, never active. Unlike the update badge, it describes the repository rather than the installed version, so it remains meaningful after the channel or active version changes. This additive output field keeps API schema 91.

#### Read current and retained outcomes

Durable management activity is available without scraping transient JSONL progress or the desktop UI:

```text
portcove --library <path> --json activity [--limit 1..200]
```

The result is an `ActivityFeed`. Its `records` are newest-first and contain each
activity once, including the complete current, attention-required and
recovery-required sets for the same SQLite snapshot. The corresponding ID lists
and `active_and_actionable_complete` describe those protected sets. `--limit`
bounds the ordinary terminal-history window to 1–200; it does not cap the complete
feed. `terminal_history_limit`, `terminal_history_count` and
`terminal_history_complete` report that window separately.

Each record has a stable `id`, typed `operation`, `target_kind` (`port`, `source`,
or `library`), optional `target_id`, `status` (`running`, `succeeded`, `failed`, or
`cancelled`), start and finish timestamps, and optional message, structured failure
and cancellation details. Core-managed update checks, install, update, policy
reconciliation, install verification, activation, rollback, backup, restore,
adoption, removal, and source registration all write this same SQLite ledger
whether initiated by the CLI or desktop. Explicit source verification is the
read-only exception and writes no activity row. Listing activity is local,
read-only, and network-free. Portcove retains the newest 1,000 ordinary terminal
records plus still-running records and records protected by pending lifecycle
recovery. Failed attention remains complete within that durable retention policy.
A `running` record means the operation has not reported a terminal result;
consumers should not infer success from it. The desktop labels a record that
remains running for 24 hours as `Unfinished`, but this is presentation only: CLI
consumers retain the original state and can choose a threshold appropriate to
their host.

Storage preflight is also local, read-only, and network-free:

```bash
portcove --library <path> --json storage
```

The response contains the resolved `library_root` plus `volume_total_bytes` and `volume_available_bytes` for the filesystem containing it. LaunchBox, Playnite, RetroBat, EmuDeck, Batocera, and other callers can use the raw byte counts to warn before a large install without scraping platform-specific disk tools. The values describe the containing volume, not Portcove's own footprint.

Before presenting an install or update confirmation, a frontend can resolve Portcove's intended work without mutating installed state:

```bash
portcove --library <path> --json plan <port-id> [--channel stable|preview|rolling]
```

The plan reports the resolved release and asset size, current platform and channel, registered game-source and BIOS requirements, containing-volume capacity, and one typed action: `already_active`, `use_staged`, `reuse_retained`, `blocked_unverified`, or `download`. These actions compare immutable artifact identity, not display version, so an upstream republish under the same tag is still an update. Planning may perform a normal conditional network lookup and update Portcove's HTTP response cache, but it does not download a release, change source registrations, switch versions, or create an activity record. `use_staged` does not imply activation: the following install's `--stage` choice still controls whether that verified release remains staged. Asset size is the upstream download size; callers must not present it as a guarantee of final extracted footprint.

### Microsoft runtimes a game needs

```bash
portcove --library <path> --json installation runtimes <port-id>
```

This read reports which Microsoft runtimes the current managed installation's
launch program, or the external registration's program, most likely needs, and
whether this Windows host has them. It returns `null` when nothing is installed.
Core reads the program's PE import table without running it, follows imports into
DLLs shipped in the program's folder, and reads a framework-dependent
`<program>.runtimeconfig.json`. Reads are bounded and never follow symlinks.

A runtime DLL that the game ships satisfies its import. So does a symlink or
junction in the program's folder, and any file in a folder between the program
and the installation root, because a launch can use one of those as its working
directory. Those files are not read, so the inspection becomes `partial`.

`inspection` is `complete`, `partial` (something could not be read, an import
name was unusable or a limit was reached, so the list may be incomplete),
`not_windows_program` or `unreadable`. `host` is `checked` or `not_windows`.
Each requirement names its `runtime` (`visual_cpp_2015_or_later`,
`visual_cpp_2013`, `visual_cpp_2012`, `visual_cpp_2010`, `directx_june_2010` or
`dotnet` with its `framework`), the program's `architecture`, `presence`, the
runtime `files` the game imports but does not ship, any `missing_files`, and
Microsoft's official `download_page`.

`presence` is `missing` only when this Windows host reports the file or .NET
framework absent and every searched folder was listed completely. Anything
Portcove cannot tell is `unknown`; `unknown` is not a failure. That includes:

- every requirement on another host, or on Windows that is not native x64 (such
  as ARM64);
- an architecture Portcove does not assess;
- an unreadable .NET registration;
- a framework whose runtime configuration uses `rollForwardOnNoCandidateFx`,
  `applyPatches` or a per-framework `rollForward`.

System DLLs are checked in the system folder Windows uses for the program's
architecture. .NET frameworks are checked under the registered or default .NET
location, using the program's top-level roll-forward policy.

Not assessed:

- whether an installed runtime is new enough;
- side-by-side Visual C++ runtimes (2008 and earlier);
- DLLs in the Windows folder or on `PATH`;
- `DOTNET_ROLL_FORWARD` and `DOTNET_ROOT`;
- delay-loaded and dynamically loaded DLLs.

The report is advisory and leaves launch available. For a recognized Visual C++
v14 architecture, `download_page` identifies Microsoft's matching installer.
The player opens the link and runs the installer in Windows, then uses Recheck
from the same installation in Desktop.

#### Before activation, in install and update review

`plan` and `installation plan` can carry the same report as
`runtime_prerequisites` on the install plan, and so can the update review's
`plan` (`GameUpdatePlan`) that Desktop presents. `plan PORT_ID` for a game with
a staged update shows the update's report. Core adds it only when the plan
would activate a verified package that is already on this computer: a staged
copy (`use_staged`) or a retained copy (`reuse_retained`). Core reads that
package's launch program with the same assessment and bounds, using the
package's folder as the installation root, and asks this host about presence.
It is absent when it was not assessed: a `download` plan (the package is not on
this computer yet; the report above applies after installation), an
`already_active` or `blocked_unverified` plan, a host that is not Windows, or a
program that is not a Windows program. An absent field is not "nothing needed".
A present report with a `partial` or `unreadable` inspection, or an `unknown`
presence, is "could not be determined".

The field is additive: older readers ignore it, and API schema, operation events
and review digests (`plan_sha256`) are unchanged. It is information only. It
starts no download, verification, process or network request, and it never
blocks or changes installation, update, activation or rollback. A host that is
not Windows asks nothing, and a failed lookup of the retained copy leaves the
field absent instead of failing the plan. Human output adds a "Microsoft
runtimes:" note after the plan only for a runtime this host reports missing
(with its `download_page`) or for a check that could not be completed, which
points to `installation runtimes` once the version is in use. Nothing is printed
when nothing is needed or everything needed is installed.

### Review and recover preparation

API schema 84 adds optional IGDB game-image metadata, `logo` / `key_art` media roles
and explicitly reviewed `edition_neutral` applicability. Strict projected listings
use format 5 when these fields occur; older listing formats retain their readers.
These descriptive fields confer no launch, installation, rights or publication
authority. The reference client does not consume game media and preserves its
existing identity and Core action decisions; event schemas remain 2–3.

API schema 83 adds `catalog.compare` / `game_comparison`, its explicit request and
optional recommendation-metadata schemas, and local followed-project organization
state. CLI and Desktop consume the same Core assessment. Missing/future optional
metadata falls back to ordinary listings; quality never grants executable trust.
Library and installed-contract versions are unchanged.

API schema 82 adds source-only preparation format 3 and the optional retained
`LaunchReadiness.preparation_mode` route. For staged originals that
have no existing mutable-data or setup owner, new installs materialize registered
sources before sealing the immutable manifest. Previously launched generations
with only declared source outputs added can be reviewed and prepared into a new
derivative; unrelated additions or changed recorded bytes are refused. These
plans omit `inputs.setup_tool`, use `source_only` mode and preserve the released
format-1/2 JSON and fingerprints. Installed interpretation 9 fences older readers.
The authenticated source receipt binds the retained definition, source, host and
conversion tool. Changed registration requires a new review; launch verifies
sealed originals without rewriting them. An install made before registering its
originals remains unprepared until this review completes. No ROM path becomes
mutable as part of this repair.

`portcove --library <path> --json preparation plan <port-id>` inspects the
upstream-managed setup family's already installed artifact and registered source
using the current host, install-root working layout and reviewed default options.
It starts no setup process,
downloads nothing, creates no activity and changes no launch readiness. Missing
installation/source/tool inputs and unsupported families return the normal typed
errors. The result binds the install/manifest/runtime, admitted definition, exact
source and its core assessment, setup and required conversion tools, host/target,
options and copied tree to `plan_sha256`. A preliminary source remains marked as
needing its upstream validator. The copy digest is an identity after existing
trust checks, never initial artifact admission or permission to execute a plan.
The exported `preparation_plan` and `preparation_options` schemas describe this
additive machine contract; unknown setup options are rejected.

`portcove --library <path> --jsonl --non-interactive preparation run <port-id>
--expected-plan <plan_sha256> --yes` applies the unchanged reviewed plan. Without
`--yes`, an interactive terminal asks for confirmation; non-interactive callers
receive a usage error. The core operation produces ordinary activity/events,
retains failed private work, and publishes only after output validation. `cancel
<operation-id>` uses the existing cancellation contract; source conversion can
finish its current step before acknowledging cancellation. A retry requires a
new review and uses another private directory.

An interrupted attempt stays retained until a caller reviews its exact private
tree. `preparation cleanup-plan <operation-id>` reports every affected file,
folder, link or special entry; the original installation, registered
source, saved-data root, backup root and logs that remain outside the action; and
an exact `preview_sha256`. Apply it with `preparation cleanup <operation-id>
--expected-preview <preview_sha256> --yes`. Core rehashes the tree under the port
and original-activity locks, consumes one action-bound authorization, and rejects
changed content without deleting anything. Accepted cleanup records the reviewed
fingerprint in an operation-owned quarantine path, then atomically moves the
reviewed private tree there before deletion. Startup retries only that same
fingerprint. Files newly created at the original staging path remain retained for
a fresh review, and the failed preparation never becomes a success. Desktop
presents the same custom review and still requires its native backend
confirmation. SQLite schema 28 durably marks the preparation process boundary
before an external conversion or setup child can start and records quiescence
only after the platform proves the owned process tree has stopped. Windows uses
a kill-on-close job established before the child can execute. Unix process groups
cannot prove that a helper did not detach, so an attempt that started an external
tool remains retained and cleanup fails closed there. Legacy or interrupted
attempts without proof behave the same way. API schema 48 adds the
`retained_preparation` repair kind and `preparation_cleanup_preview`; operation
event schema remains 2.

For definitions with reviewed managed output ownership, `exec` validates the
prepared installation and launches it without materializing sources or starting
setup. New receipts bind definition, source, artifact/runtime, host and default
options. A changed definition or source requires preparation again; missing or
modified immutable output fails launch validation. Small readiness metadata is
checked against its registered manifest, and launch verifies the complete managed
output before restoring saves. Existing completed installations without a new
receipt retain their manifest-bound setup/source compatibility path; a missing
receipt that was previously recorded cannot fall back to legacy readiness.
Preparation tools are retained as production provenance, not prerequisites for
playing already verified output. Unmigrated definitions retain existing adapter
behavior. Desktop exposes the same core plan, confirmation, events and operation
cancellation, with reviews scoped to the selected library generation.

### Managed saved data and backups

Save managers and launcher integrations should ask Portcove for its canonical roots rather than constructing internal paths:

```bash
portcove --library <path> --json paths <port-id>
```

The response contains `user_data_root` plus the active, previous, and staged install roots when those versions exist. Back up the complete user-data root: catalog persistence rules may include saves, configuration, controller bindings, mods, generated assets, or upstream-specific portable state. The path remains canonical even before the directory has been populated. Treat install roots as read-only implementation state and never modify SQLite directly.

In human output, `paths` labels the canonical Portcove data folder and also
shows the active installation's confirmed backup collection folder if known.
Run `--json backup list <port-id>` for the file rules and backup history.
An installation you maintain shows its registered folder and program. The game
can keep saves in a different profile. Use `--json status <port-id>` for the machine-readable
external registration coordinates and consult the project's setup instructions
for its save location.

Portcove can also create and enumerate its own immutable snapshots:

```bash
portcove --library <path> --json backup create <port-id>
portcove --library <path> --json backup list <port-id>
portcove --library <path> --json backup restore <port-id> <backup-id> --yes
portcove --library <path> --json backup delete <port-id> <backup-id> --yes
```

`backup create` first collects mutable data from a previously launched active release, then copies the complete canonical user-data root into a private directory and publishes it as `backups/<port-id>/<backup-id>` with an adjacent `backup.json` manifest only after the copy is complete. Every copied file and the manifest are flushed. The same-volume rename gives atomic namespace visibility to running processes. On Linux filesystems that accept directory `fsync`, Portcove additionally synchronizes the staged directory tree and the backup parent before reporting success, covering that supported directory-durability boundary. Other platforms and Linux filesystems that reject directory synchronization do not receive that claim, so a successful backup there does not promise that the final directory entry survives sudden power loss even though partial data is never published during normal execution or process failure. The result reports its stable ID, absolute path, creation timestamp, file count, byte count, and deterministic tree SHA-256. Empty roots fail with `not_found`; a symlink, non-Unicode path, or unsupported filesystem entry fails closed with no published partial backup. `backup list` is local, read-only, network-free, and returns a `BackupInventory`: verified backups remain newest-first while missing, unreadable, malformed, identity-mismatched, unsupported, and recovery-required entries are reported individually. Active private publication staging remains hidden. Damaged unrelated entries do not prevent creation of another backup. All backup commands validate the port against the embedded catalog.

Before an update installs, a staged version is activated, or a rollback runs, Portcove snapshots the game's managed saved data through the same path as `backup create`, so the saves from just before the version changed can be restored. A game whose saves are `external-user-owned` is skipped, and so is a game with no saved data yet; that skip is recorded in Activity. Each snapshot carries an `automatic` label in `backup list` JSON (`operation` of `update`, `activation` or `rollback`, with `from_version` and `to_version`); manual snapshots omit it and the human listing shows a `KIND` column. If the snapshot fails, the version change stops before it modifies anything and reports the failure. Portcove keeps the newest five automatic snapshots per game and removes older automatic ones through the normal backup deletion recovery path; it never removes a manual snapshot. Staging a version without activating it, and an update that is already installed, take no snapshot. The per-library `automatic_snapshots` setting defaults to on and travels with the library. Desktop reads this policy in Saves & backups, Versions & updates, and the activating update review. To change it, go to Settings → Library and storage. Backup history shows completed snapshots. The CLI has no command to change this policy.

`backup restore` is destructive to current persistent data and therefore requires confirmation, or `--yes` for an unattended caller. It copies the selected snapshot into an operation-private staging directory, recomputes and compares its file count, byte count, and tree SHA-256, then creates an automatic safety backup of current non-empty data before replacing the canonical user root with same-volume renames. Those renames and the lifecycle journal prevent another running process from observing a partial staged tree and allow unambiguous process-crash recovery; they are not a cross-platform sudden-power-loss guarantee. A missing, mismatched, symlinked, or tampered backup fails before live data or the backup list changes. The result includes both `restored_backup` and the new `safety_backup`; the latter is absent only when no current files existed. Restore does not modify application versions or original game sources, and the restored data is synchronized into the active release on its next Portcove launch.

For games with a selected mod setup, a full restore requires the backup's exact
enabled packages, native load order, and supported mod settings to match that
setup. A mismatch, missing package, or unrecognized file in the mods folder
holds the restore and preserves the backup and current data. Choose a matching
backup or setup. Where supported, save-only import can recover progress. An
interrupted full restore keeps its verified backup receipt with the operation
and rechecks the setup before publication or synchronization. After commit, a
restart can finish removing the private staging files without publishing the
backup again. Library database schema 67 requires clients that enforce this
restore and launch contract. Close older clients before opening the library
again.

Before a game launches, Portcove also checks that the selected setup's exact
packages remain in the mods folder. Review changed, missing, or unexpected files
in Setups and mods before playing.

`backup delete` also requires confirmation or `--yes`. Declining an interactive backup restore or deletion is a successful neutral result that says no changes were made; unattended use still requires `--yes`. Deletion validates the selected snapshot and records a core-owned lifecycle operation with the exact original and private quarantine paths before moving that directory out of the visible backup set. The journal advances after quarantine, filesystem removal, and commit. On restart, Portcove completes an unambiguous authorized deletion, including a partially removed quarantine; it never treats both paths, neither pre-publication path, a reappeared visible backup, or out-of-root paths as successful deletion. Such state remains recovery-required in backup inventory and `doctor`. This is process-interruption recovery and visibility isolation, not a cross-platform sudden-power-loss claim. Current persistent data, application versions, original sources, and every other backup remain outside the deletion target.

### Portable saves

Portable saves move only a game's classified save progress between devices.
They are not a backup and not a library transfer: settings, controller and
window layout, mods, generated files, files made from your originals, Portcove
records and unrecognized files stay on each device.

```bash
portcove --library <path> --json saves export-preview <port-id>
portcove --library <path> --json saves export <port-id> --output <new-file> --expected-content <content_sha256>
portcove --library <path> --json saves import-preview <port-id> <file> [--remove-local-only-saves] [--replace-diverged-progress]
portcove --library <path> --json saves import <port-id> <file> [choices] --expected-preview <preview_sha256> --yes
```

The only qualified contract is `shipwright-save-files-v1`: Ship of Harkinian
9.3.1 managed by Portcove on Windows x86-64 or Linux x86-64, with the same
version on both devices. `Save/file1.sav`, `Save/file2.sav` and `Save/file3.sav`
move. `Save/global.sav` (file-select options), `shipofharkinian.json`, `imgui.ini`,
`mods`, `randomizer`, `logs`, `saves`, `SoHTimeSplitData.json`, `oot.o2r`,
`oot-mq.o2r` and every other entry stay local; each review lists them with their
role. Other games, versions and platforms report a blocker rather than guessing.
Saves made with mods or enhancements may depend on the same choices on the other
device; those are not moved.

`export-preview` lists exactly what moves and what stays. `export` takes the
per-game lock (a running game blocks it), collects the game's latest writes, and
refuses if the content no longer matches the reviewed `content_sha256`. It
creates a new file outside the library folder and never replaces one; it also
waits for any unfinished restore or backup deletion to be recovered first. The file is a bounded JSON document
that names its game, contract, version and platform and carries each save with
its size and SHA-256; import rejects unknown fields, other contracts, any path
outside the contract's exact files, and any checksum mismatch. It contains no
library paths, settings or credentials, but it is your save progress: keep it
private.

`import-preview` is read-only and reports the source and destination identities,
each file's effect (`add`, `replace`, `unchanged`, `remove` or `keep-local`), what
stays local and any blockers. Progress is related by content, never by
timestamps. `continues` means the file's progress was made from exactly this
device's current saves; `diverged` means Portcove cannot confirm that (both
devices changed, or history is unknown). A diverged import that would replace
any save on this device requires `--replace-diverged-progress`; one that only
adds slots does not. Save slots present only on this device are kept unless
`--remove-local-only-saves` is chosen. The file's platform and version must both
be in the contract, and a save name that differs from the expected name only by
capital letters is refused rather than reviewed as a different file. The review's
`preview_sha256` binds the file, the choices and current player data.

`import` repeats the review under the per-game lock, consumes one-use consent
bound to that state, collects the game's latest writes and refuses if anything
changed. It then publishes a normal backup of current data with the reviewed
saves applied and restores it through the ordinary [backup restore](#managed-saved-data-and-backups)
path: a safety backup of current data is made first, and the journaled restore
owns interruption recovery. The result names both backups, so either branch can
be restored later. If restore fails after the imported-state backup exists, the
error's `imported_progress_snapshot` detail names it. Each player-data folder
keeps `portcove-portable-saves.json`, the last synchronized content digest; it
travels with that data through backups and restores. Editing save files outside
Portcove cannot be detected, and a hand-edited file can claim to continue from
this device's saves; either may be treated as continuing progress, but the review,
confirmation and safety backup still apply. Known limitations: after an import
that keeps local-only slots, the next import from the other device is reported as
diverged even if it continued from the imported saves; and if the final restore
step refuses because data changed, the imported-state backup it already made stays
in the backup list as an ordinary backup.

Automated tests cover classification, file integrity, version and game
blockers, conflicts, deletion choices, changed input, a running game and
interruption recovery. They do not show that the game loads moved saves; that
remains a separate qualification for the exact device pair.

### Save folder transport

A save folder is an optional, player-chosen location for moving the same
classified saves between devices: a removable drive, a network share, or a
folder another sync tool already mirrors. Portcove adds no account, service or
background syncing, and connecting a folder grants nothing: every push and pull
is a separate request that names the folder.

```bash
portcove --library <path> --json saves folder-status <port-id> --folder <dir>
portcove --library <path> --json saves folder-push <port-id> --folder <dir> --expected-content <content_sha256>
portcove --library <path> --json saves folder-pull-preview <port-id> --folder <dir> --content <sha256> [choices]
portcove --library <path> --json saves folder-pull <port-id> --folder <dir> --content <sha256> [choices] --expected-preview <preview_sha256> --yes
portcove --library <path> --json saves folder-set-aside <port-id> --folder <dir> --content <sha256>
```

The folder must already exist and must be outside the library; a missing or
unreadable folder is reported as unavailable. Portcove writes only under
`portcove-saves/v1/<port-id>/`: each push adds one immutable saves file named by
its content digest. Pushing the same saves again, including at the same moment
from another device, writes nothing, so retries and duplicate copies made by other
sync tools are harmless. Portcove never overwrites or deletes files in the
folder. Temporary files from interrupted copies are ignored; saves files that are
damaged or do not match their name are ignored and listed under `problems`, and
a damaged file under this device's own name is kept for inspection and the push
is refused. Push history has no saves-file count limit. Each status read newly
verifies at most 256 MiB of saves files and remembers what it verified, so a
longer history finishes over later reads: until then `complete` is false and
`next_step` is `incomplete`. A pull continues reviewing until the history is
complete. A folder holding more than 65,536 names of any kind is reported as
incomplete (a saves file can still be imported directly).

`folder-status` is read-only. It lists every saves file with its source version
and platform, whether it matches this device's qualified game version
(`compatible`), whether it is the latest on its branch (`head`), whether it was
set aside, whether this device already includes it, and its relation to this
device's saves. `next_step` is `unavailable` (folder not connected; local play and
backups are unaffected), `blocked`, `incomplete`, `up-to-date`, `push`, `pull` or
`choose-progress`. Only compatible heads are offered. Relations follow each
file's recorded history in the folder, so progress that continued over several
sessions on another device still reads as `continues`. That history is recorded
by whichever device wrote each file and is not proof: the pull review still lists
every file it would replace, with the safety backup behind it.

`folder-pull-preview` and `folder-pull` are the [portable save import](#portable-saves)
review and apply for one file in the folder, with the same consent, locking,
safety backup and recovery; a changed or missing folder after review refuses.
When a pull from different progress actually replaces or removes saves on this
device, this device's own branch in the folder (its current saves or its last
pushed saves) is set aside; a pull that only adds slots sets nothing aside.
`folder-set-aside` sets aside another device's saves when you keep this device's
progress. Setting aside only adds an empty marker under `superseded/`; the saves
file stays in the folder and can still be pulled explicitly. A device whose
current saves were set aside elsewhere reports `local_set_aside` and
`choose-progress`, never `up-to-date`, so mutual choices cannot hide a difference.
Deleting slots on one device never deletes them elsewhere unless
`--remove-local-only-saves` is chosen on the pulling device.

### Concurrency and failure-isolated batches

Mutating commands, verification, and `exec` use a cross-process lock for the selected port. A second frontend targeting that same port fails immediately with `error.code: "conflict"`, exit code 14, and `details.port_id`; it should retry later rather than run a competing operation. The launch lock remains held through game exit and post-exit mutable-data collection. An unfinished durable launch request continues to block the port even if its supervisor crashes. Desktop startup or `launch recover <request-id>` recovers only the exact recorded child/start identity/install before committing a failed terminal outcome. For reviewed Windows tracked handoffs, Portcove keeps a separate member-query handle before starting the game. If the supervisor exits during play, the helper holds the session until exact job membership and the installed identity allow recovery. A live supervisor, PID/start mismatch, ambiguous spawning phase, legacy missing identity, or changed install fails closed for manual review. Recovery can wait for an exact still-running child and then collect from the recorded install; it cannot claim that hard termination allowed a game to flush data. Completed request rows remain reconnectable evidence without blocking a later launch. Commands for other ports continue independently. `capabilities.port_operation_locking` is `per_port_fail_fast` when this contract is available.

An update also reuses a matching artifact already retained as a rollback or inactive installation. Before reuse, activation, rollback, or launch, Portcove checks the registered manifest identity and current critical executable/library/bootstrap bytes. `--stage` marks the checked local artifact for activation, while a normal update promotes it without another download. An install migrated from an older schema without immutable identity must be replaced or re-adopted; Portcove never fabricates its provenance.

`check --all`, `reconcile --all`, and `update --all` are failure-isolated and operate on installed ports. Every port produces an outcome with its own `port_id`, `ok`, `result`, and `error` fields. A metadata, source, verification, or download failure for one port does not suppress other results. Completing the batch returns exit code 0, so schedulers must inspect each outcome's `ok`; a command-level setup failure still uses the normal non-zero exit codes. `update --all --stage` stages successful updates without activation. Without `--stage`, each port's stored update policy is honored: a `stage` policy remains staged while `notify` and `automatic` ports activate the requested update. A source override is deliberately rejected with `--all` because one path cannot safely satisfy multiple source profiles.

`source verify --all` follows the same batch rule, keyed by `profile_id` rather than `port_id`. `capabilities.failure_isolated_batches` advertises these contracts so launchers do not need to infer support from a Portcove version string.

### Exit codes

| Code | Meaning                               |
| ---: | ------------------------------------- |
|    0 | Success                               |
|    2 | Usage or confirmation required        |
|    3 | Unsupported channel/platform/workflow |
|    4 | Not found                             |
|    5 | Invalid source                        |
|   10 | Network failure                       |
|   11 | Verification failure                  |
|   12 | Installation failure                  |
|   13 | Local state failure                   |
|   14 | Conflict                              |
|  125 | Launch setup failure                  |

For `exec`, a successfully started game returns its exit code when it fits the portable `0..=255` process range. Native Windows crash statuses and other out-of-range codes map to `1`, never `0`, while termination without a code maps to `125`. Integrators should treat the structured `error.code` as authoritative for management commands.

### Environment

- `PORTCOVE_LIBRARY`: overrides the default library root.
- `PORTCOVE_PREFERENCES`: optional absolute host-preference file override for portable/test hosts.
- `PORTCOVE_GITHUB_TOKEN`: preferred optional GitHub API token for unattended update checks.
- `GH_TOKEN` / `GITHUB_TOKEN`: compatible fallbacks when the Portcove-specific token is absent.
- `PORTCOVE_GITHUB_CLIENT_ID`: public GitHub App client ID used by device login. It may be embedded at build time or provided at runtime; it is not a client secret.
- `PORTCOVE_PORT_ID`: supplied to launched ports.
- `PORTCOVE_USER_DATA`: stable per-port mutable-data directory.
- `PORTCOVE_SOURCE`: registered source path when the port needs one; not supplied when a self-contained installation launches without its original.
- `PORTCOVE_CACHE`: generated-cache location for applicable adapters.
- `PORTCOVE_CHDMAN`: optional full path to `chdman`; an invalid explicit path fails closed instead of falling back to another copy.
- `PORTCOVE_DOLPHIN_TOOL`: optional full path to `DolphinTool`; an invalid explicit path fails closed instead of falling back to another copy.
- `DOLPHIN_HOME`: optional Dolphin installation directory hint used after `PATH` discovery.
- `MAME_HOME`: optional MAME directory hint used after `PATH` discovery.
- `RETROBAT_ROOT`: optional RetroBat root hint used to inspect its MAME and tools subdirectories.
- `PORTCOVE_TEMP_DIR`: optional parent directory for operation-specific temporary disc extraction; useful when the system drive lacks working space.

Adapters and reviewed catalog entries may additionally set an upstream-native variable such as `SHIP_HOME` or `POKEPORT_IMPORT_ROM`, create a documented portable-mode marker, and prepend fixed launch arguments. Consumers should treat all environment fields, portable markers, and built-in arguments as Portcove-owned and add only game-specific arguments after `--`.

Environment tokens take precedence over a credential saved by Portcove. Tokens are sent only as bearer authorization to the configured GitHub API origin. Release assets, checksum URLs, redirects to other origins, operation journals, structured output, SQLite state, cached response bodies, and child-game environments never receive the token.

There is no prompt unless an operation needs confirmation. Pass `--non-interactive` from frontends and services.

### Signed catalog delivery

`catalog definition-refresh <stable-id> --metadata-base-url <https-base>
--targets-base-url <https-base>` refreshes one official identity under the fixed
compiled authority already installed in the library. The locations supply no
root, key, grant or executable input. Unconfigured or unprovisioned authority
refuses before network work or activity creation. The `refresh_schema: 1` result
reports `selected`, `ineligible` or `revoked`, the policy/assessment changes and
durable selection. A subsequent CLI invocation loads that selection; existing
Core service instances retain their constructor catalog snapshot.

Core acquires one authenticated metadata snapshot, admits the exact policy and
any required launch assessment, then selects through existing eligibility gates.
Revocation needs no candidate download. A separately valid restrictive policy can
remain committed when a companion fails: error details report
`definition_refresh_phase`, `definition_policy_changed` and
`definition_launch_assessment_changed`. Retry after repairing the authenticated
input; a generic refresh cannot clear a hold. Acquisition is cancellable until
the existing publication seal. The command emits existing update-catalog events,
advertises `catalog.definition-refresh` and exports `definition_refresh` without
changing envelope/event versions. It performs no game install, update or launch.

`catalog definition-authority` separately reviews the independent definition
authority compiled into this release. Its `provisioning_schema: 1` result includes
`configured`, library/anchor identities, `installed` and `expected_plan`.
Current builds have no configured anchor and refuse application. A separately
approved configured release can apply with
`catalog definition-authority --apply --expected-plan <expected_plan>` and
explicit confirmation (`--yes` in noninteractive use). There is no root/key/file/URL
input. Core recomputes the exact library and retained-state fingerprint in its
transaction, inserts once, preserves exact retries without writes and refuses
conflicts, stale reviews or incomplete retained history. This does not grant
publisher policy or install games. See
[fixed-anchor provisioning](DEFINITION-DELIVERY.md#exact-definition-availability-policy)
for trust and recovery limits. `capabilities.commands` advertises the command;
`schema export` adds `definition_authority_review` and
`definition_authority_provisioning`. The existing API envelope and event versions
are unchanged; provisioning emits no operation event.

API schema 7 adds catalog provenance to `doctor`, public-key trust and selection state, signed-envelope/payload schemas, reviewed catalog updates, and the `update_catalog` activity operation. Operation event schema stays at 2.

- `catalog status`: current effective provenance, trusted public keys, highest accepted sequence, valid rollback/cache availability, and `state_sha256`.
- `catalog trust-key <64-character-public-key-hex> [--yes]`: explicitly trust a publisher. Non-interactive callers need `--yes`; verify its fingerprint independently first.
- `catalog revoke-key <key-id> --expected-state <state_sha256>`: remove trust and immediately recompute fallback.
- `catalog update --file <signed.json>` or `--url <https-address>`: verify and return a read-only plan with added or changed port IDs, candidate display names, validity, publisher fingerprint, and `plan_sha256`. That list does not enumerate removed entries. The existing `changed_port_ids` field remains available to JSON consumers.
- The same command with `--apply --expected-plan <plan_sha256>`: reread, reverify, and atomically publish only the reviewed candidate against unchanged trust/selection state.
- `catalog rollback --expected-state <state_sha256>`: select the still-trusted, unexpired previous catalog. The replay floor never decreases, and the rejected newer version is not retained as fallback.
- `catalog use-embedded --expected-state <state_sha256>`: choose the built-in catalog without discarding trust, cached versions, or replay history.
- `catalog use-cached --expected-state <state_sha256>`: reverify and select the cached signed catalog without downloading or admitting an older external candidate.

Human catalog reviews show the active source, exact publisher/key identities,
full catalog and review hashes, issued/expiry times and rollback/replay facts.
Trust a public key only after verifying it through a trusted channel. Completed
catalog operations report the resulting active catalog and fallback state;
they do not install or update game files. Definition refresh keeps policy and
launch-assessment changes separate from selection and eligibility.

Local-file review does not write library domain state. Explicit HTTPS delivery is anonymous, bounded to 16 MiB (4 MiB before library writer protocol 60) and 20 seconds, and rejects redirects, userinfo, fragments, and non-HTTPS URLs. Catalog application supports cross-process cancellation and CLI Ctrl-C/SIGTERM until publication admission; SQLite activation, replay advancement, and the terminal activity outcome commit together. A service command uses the catalog snapshot it opened with; subsequent commands see the new selection. See [SIGNED-CATALOG.md](SIGNED-CATALOG.md) for the exact signing contract and offline publisher utility.

## Local profiles and mod packages

A profile is a stable local setup for one port. Its identity is an opaque ID, never
a display name, source-profile ID, path or active installation. Each profile keeps
requested intent (update policy) apart from immutable, digest-sealed revisions that
bind the exact retained build, original inputs by content and storage identity,
loader contract, package closure, typed orderings, consequential settings and save
group. A retained-build reference keyed by the profile ID keeps every revision's
build protected (see [earlier builds](#earlier-builds-stay-offered-for-recovery)).

`profile list` and `profile setups` check the retained runtime's immutable files. Desktop's ordinary
setup view instead reports `build_availability: "present"` after checking the
registered installation identity, manifest, executable presence and current
policy. That preview does not check all installed file contents. It leaves
`verified` for full inspection; setup copies, launch and other consequential
operations keep their existing checks before changing data or running a game.

```text
portcove --library PATH --json profile list PORT_ID
portcove --library PATH --json profile setups PORT_ID
portcove --library PATH --json profile ensure-default PORT_ID
portcove --library PATH --json profile copy PORT_ID PROFILE_ID NAME [--current-build] [--progress-from-revision SHA256 --progress-target-install INSTALL_ID --progress-target-revision SHA256]
portcove --library PATH --json profile create-clean PORT_ID SOURCE_PROFILE_ID NAME --expected-revision REVISION
portcove --library PATH --json profile revisions PORT_ID PROFILE_ID
portcove --library PATH --json profile original-instances PORT_ID PROFILE_ID REQUIREMENT_ID
portcove --library PATH --json profile select-original PORT_ID PROFILE_ID REQUIREMENT_ID INSTANCE_ID --expected-revision N
portcove --library PATH --json profile relink-original PORT_ID PROFILE_ID REQUIREMENT_ID SOURCE_PATH --expected-revision N
portcove --library PATH --json profile policy PORT_ID PROFILE_ID keep-current|review-updates|automatic-eligible
portcove --library PATH --json profile install-package PORT_ID PROFILE_ID FILE --expected-revision N [--allow-mod-code SHA256]
portcove --library PATH --json profile set-package PORT_ID PROFILE_ID NATIVE_ID on|off --expected-revision N
portcove --library PATH --json profile activate PORT_ID PROFILE_ID
portcove --library PATH --json profile live PORT_ID
portcove --library PATH --json profile inspect-mod-file PORT_ID FILE_NAME
portcove --library PATH --json profile preserve-mod-file PORT_ID FILE_NAME --expected-plan SHA256
portcove --library PATH --json profile setups PORT_ID
portcove --library PATH --json profile revise PORT_ID PROFILE_ID REQUEST.json
portcove --library PATH --json profile recover-plan PORT_ID PROFILE_ID REVISION
portcove --library PATH --json profile recover PORT_ID PROFILE_ID REVISION --expected-plan SHA256 --yes
```

Register each original through the existing source command. A customized setup
can choose an admitted saved instance by ID, which stores a new revision. Default
uses the game's current saved source. Relinking checks the original's content
and storage representation before changing its saved location. All setups
bound to that exact instance use the new location, including retained
revisions. A runtime with prepared game data already holds its original input.
Prepare another runtime to use a different original. The prepared runtime can
still play when its saved input is missing. In Desktop, open **Review original
game files** in the customized setup. Choose a registered original when the
installation consumes that input, or use **Find the same original** to update
the saved location. Portcove checks the file before saving either choice.

Library schema 63 keeps admitted instances in addition to the existing source
default. Re-registering another original changes the default and preserves the
instances that customized setups already select. Removing the game's default
source registration forgets that exact instance's saved path, including for
customized setups that use it. Their saved identity can still be relinked.
Other admitted original instances remain available.
Use a Desktop or CLI version that supports schema 63 to open that library.
A whole-library export with additional original instances or saved sources in
the library inbox uses metadata schema 12. When copying that library, saved
paths within its source inbox move with the inbox. Paths to external originals
stay as saved.

`profile remove-package PORT_ID PROFILE_ID NATIVE_ID --expected-revision REVISION`
removes the mod from this setup and the live mod folder when the setup is selected.
Earlier revisions keep its exact package bytes. An enabled mod that depends on it
or a changed package file holds removal. In Desktop, choose Remove beside the mod
and confirm.

`setups` is read-only and reports in one result whether the game has reviewed mod
support (`supported`), the package types it loads, its profiles, what is live now
and unattended updates held for review (`held_updates`, see
[unattended updates](#unattended-updates)); Desktop's Setups and mods view reads the
same result.

`ensure-default` gives an installed port its equivalent default profile and is safe
to repeat; a player with one setup needs nothing else. `copy` starts a new profile
from a profile's current revision with its own save group and fresh progress by
default. To copy supported saves, supply the current source revision digest,
exact destination installation ID and destination revision digest. Without
`--current-build`, the destination revision is the source revision. With
`--current-build`, it is the current Default revision. Portcove
checks both installed save contracts and copies only reviewed save slots into
the new save group. Shipwright 9.3.1 is supported on the reviewed Windows and
Linux save paths. Mods may affect whether copied saves load.
When the active runtime changes, Default receives a new revision with
that runtime in the same library transaction. Its save group and earlier
recovery builds stay available. Run `ensure-default` to refresh a Default
revision left behind by an older client before copying or exporting it. Desktop
offers Refresh Default setup when the recorded installation differs. Library
database schema 62 requires Desktop and CLI versions that coordinate this
change. Other profiles launch the exact build their revisions name, so a game
update never changes a customized setup. `copy --current-build` makes an upgraded copy on the current
build instead, leaving the source profile, its build and its progress unchanged.
Default keeps up to 16 superseded builds offered for recovery. An update past
that retires Default's oldest offer in the same transaction, so updates never
stop at the bound. The build the selected setup projects and the newest offer
(the rollback target) are never retired by this policy, and an interrupted
setup switch must finish first; the update then refuses before it publishes.
Retirement keeps the recorded setup revision, its exact build identity and
progress, and library schema 78 records it under `retired` in
`installation reference`. These records are local history: they are removed
with their setup reference or with the port, and library export and import do
not carry them (the exported setup revisions still name every build they used).
Retirement only ends the offer: the installation stays
on disk and can be bound again. Once no setup offers it and it is neither
active nor the rollback target, `installation reclaim-plan` and
`installation reclaim` remove it on its own (see
[Reclaim superseded installed versions](#reclaim-superseded-installed-versions)).
A player can also retire a chosen offer earlier with `installation reference-retire`.
Stale `--expected-revision` values fail as `conflict`.

Clients can offer `profile create-clean` when `capabilities.commands` includes
`profile.create-clean`. It creates a named setup on the reviewed source
revision's exact verified runtime and original bindings. It starts with fresh progress and
the runtime's built-in features. It omits added mod packages and their saved
options. The source remains selected and keeps its own
mods and progress. In Desktop, Create clean setup appears when the selected
runtime is verified and no verified setup is ready for clean play.

`recover-plan` reviews an earlier revision from `profile revisions`. It lists
the retained runtime, packages, enabled state, native order, settings,
original availability, standing update policy and any holds. Applying the exact
plan appends a new revision and keeps current progress. Recover an older save
separately through the save recovery workflow. Default follows the active
runtime, so use game rollback first when Default's earlier runtime is available
there. If live setup recovery was interrupted, run `profile activate` for the
selected setup to finish it before playing. In Desktop, open Setup history
under Setups and mods to review an earlier revision. Use Finish using with the
setup's name when a previous change still needs to finish. Library database
schema 65 requires Desktop and CLI versions that honor interrupted recovery
before launch.

`install-package` inspects a local archive without extracting or executing it, stores
its bytes by SHA-256, records a new revision and, for the selected profile, deploys
it into the port's `mods` folder. It refuses traversal, absolute or backslash paths,
case aliases, device names, links, encrypted entries, oversized declared sizes,
archives carrying executable files and unsupported package types. Only ports with a
reviewed mod contract accept packages (currently Ship of Harkinian `.o2r`/`.otr`
and [Zelda 64: Recompiled](#zelda-64-recompiled-mods) `.nrm`); others return
`unsupported`. A computed digest establishes bytes, not publisher
authenticity.

Only files the selected revision installed are ever changed. Ship of Harkinian's
empty `mods/custom_mod_files_go_here.txt` stays in place when setups switch.
Other unknown entries, a changed marker, and installed files edited outside
Portcove hold the operation and are listed by `profile live`. `activate` parks
the departing profile's saves and settings, restores the arriving profile's,
and reconciles mods
from the exact revision. On Windows, this includes Shipwright's checked
working-directory save paths. The switch journal records the paths it parks.
Older interrupted switches hold if the ownership of those paths is ambiguous.
Until launch (or an immediate refresh of
the installed build) has restored the new live data, collection is suspended so a
stale build copy can never overwrite the selected profile or resurrect a disabled
mod.

### The game's own mod list

Ship of Harkinian keeps its enabled mods and their order in the
`gSettings.EnabledMods` entry of `shipofharkinian.json`, naming each mod by its file
name without the extension. At startup it enables every `.o2r`/`.otr` in `mods` that
the list does not name, so a disabled package must be absent from the folder (which
Portcove ensures) and the profile's order takes effect only when written into the
list. Portcove writes that entry from the selected revision after every change,
switch and before each launch, keeping every other key in the file. The
`asset-override` order is the list order; the game adds archives in that order and
the last one providing an asset wins. Only the profile's own entries are rewritten:
entries for mods the player placed in `mods` themselves keep their positions.
Installing a package the game would load as an installed mod (the same name without
extension, ignoring case, such as `HD Link.o2r` for `HD Link.otr`) replaces it and
keeps its place in the order; `provider-plan` reports it under `replaces`. Two such
packages in one provider file, and names containing `|<>"?*`, are refused before
anything is authorized. A revision the game could not load unambiguously is refused
when it is created, including a new profile from a recipe (whose plan holds it), and
a switch to an older revision with such packages refuses before anything is parked.

An unmanaged or edited file in the live mods folder can hold a setup change.
Use `profile inspect-mod-file` to review a single regular file and its exact
bytes. Then use `profile preserve-mod-file` with the reviewed digest. The
file stays under `user/.portcove-profiles/<port>/preserved` in the library,
outside the game's mods folder. For an edited managed file, Portcove also
restores the exact recorded package that belongs to the selected setup. The
review relates to one file. A changed file or an
occupied destination stops the move. An interrupted move is reported by
`profile live` and finishes through the normal setup lifecycle when its
recorded locations still agree.

Library schema 66 coordinates writers while a mod file move is pending.
Use a compatible Desktop or CLI to resume the operation before changing
the selected setup or restoring a backup.

Use the returned location with ordinary local package review to adopt an
eligible archive. Preservation by itself grants no execution consent. For
directories, linked files or names the loader contract cannot manage, close
the game and review the entry in the mods folder before moving it manually.

`profile live` reports `native_list`: `in-sync`, `not-written`, `reordered`,
`differs` (with `missing` and `unexpected` names) or `unreadable`. Portcove
records supported game-menu reorders after supervised play. For Recomp, an
explicit enabled list can also turn off known managed mods. The disabled
packages remain available in Portcove and their deployed files are removed
from the next launch. A missing list is initialized from the setup. Ship's
Clear List requests a rebuilt list and keeps the setup's enabled packages.
Use Portcove to turn individual Ship mods on or off.

An unexpected enabled entry or a disable that would break a dependency stays
visible for review. Check your enabled mods and their dependencies in Setups
and mods before playing. Other configuration keys and unmanaged list entries
are preserved.

These behaviors come from Shipwright 9.2.3 (`cb71e22a`) and 9.3.1 (`f0599f96`)
and libultraship (`fdcaf633`) source; they have not yet been observed in a running
game. The catalog follows the latest Shipwright release, so a change to this list
upstream needs a new review.

### Zelda 64: Recompiled mods

`zelda64-recomp` uses the same profile commands with a second, different loader:
the Recomp runtime's `.nrm` packages (a zip with a `mod.json` manifest). Portcove
reads the manifest without running anything and names the mod by its manifest mod
ID, not its file name: the package is stored and placed in `mods` as
`<mod ID>.nrm`, so a renamed download is still the same mod, and installing a
package with an installed mod's ID replaces it. An ID that some supported system
cannot use as a file name (a device name such as `NUL`, or one too long) is refused
before anything is stored. The manifest's version is recorded with the package.
The top-level `description` may contain LF or CRLF line breaks within the
4 KiB text limit. Display names and short descriptions remain single-line.

A package that names another game is refused with nothing recorded. A package
that carries recompiled game code (`mod_binary.bin`/`mod_syms.bin`, which the
runtime recompiles and runs inside the game) is refused as `usage` until the player
allows code for those exact bytes: the refusal's `sha256` detail names them, and
`install-package ... --allow-mod-code SHA256` installs the package only when that
digest matches. The consent is kept per game in the library and covers only those
bytes, so a later version, a recipe or a hand-written revision with other bytes
needs its own consent, and other setups may use bytes already allowed. Portcove
checks it again whenever it records a revision, switches profiles or places
packages, before anything changes: a revision that would run code without consent
is refused as `conflict` with nothing changed, and installing the same file again
with `--allow-mod-code` lets it continue. Portcove therefore never records,
enables or places mod code without consent. Files a player puts in `mods`
themselves are not Portcove's: they are reported as files the setup did not add,
never adopted into a setup that would run them. A reviewed provider install can
add an eligible RecompiledCode mod with explicit permission for its exact bytes.
An automatic update waits for review when the new package runs code. Permission
covers execution of the reviewed bytes. Packages that load code from outside themselves
(`native_libraries` host libraries, `*.offline.nrm`) or contain files an operating
system runs directly stay refused, even with consent.

Desktop asks the same question: after a package is chosen it reads what the
package would run, and a package whose code was not allowed before shows the mod's
name, that it runs code inside the game, that Portcove cannot tell whether the code
is safe, and the exact SHA-256 the permission covers. Only **Allow its code and
add** installs it, bound to that digest.

Required dependencies become package requirements. A mod needing a mod that is not
installed is refused until that mod is installed, and a mod that is on cannot be
left on while a mod it needs is turned off; turn the dependent mod off first.
Dependencies on mods built into the runtime (`mm_recomp_dpad_builtin`) and the
special `.` (the mod itself) and `*` (the runtime) entries need no separate package.
Portcove checks the installed runtime and the minimum versions of required mods
before applying or launching the setup. A positive minimum for a built-in mod
needs version evidence for that runtime. Zelda64Recomp 1.2.2 supplies D-Pad 1.0.0.
The native loader handles optional dependencies and their ordering effects.

The runtime keeps enabled mods and their load order in `mods.json`
(`enabled_mods` and `mod_order`, by mod ID). Portcove projects the profile's
enabled mods and order when needed, keeping
other keys and entries the player owns, such as the built-in mod or their own
mods, in place with their state. `mods.json` is one of the port's persistent
paths, so each profile keeps its own. `profile live` reports `native_list`.
Portcove records supported menu reorders and disables as the next setup revision
after supervised play. Disabled packages remain in the setup, but their
deployed files stay out of the next launch. An unrecognized enable or a change
that would break a required dependency stays visible for review. The order is
kept, but which of two mods changing the same asset wins is not established, so
`profile setups` reports `later_mods_take_priority: false` and Desktop says only
that mods load in this order.

A Windows run of Zelda64Recomp 1.2.2 exercised exact code consent, native menus,
configuration changes, setup switching and restart. The newer minimum-version
checks and recovery still need native qualification.
[Windows trial evidence](https://github.com/boburning/portcove/issues/1457#issuecomment-6890575275)

The runtime behavior was reviewed in Zelda64Recomp `54950a10`, N64ModernRuntime
`df7e820d` and N64Recomp `c1a6dc93`. Portcove reads and writes `mods.json` and
retains `mods.json.bak` with each setup.

The pinned runtime reads `mods.json` first and tries `mods.json.bak` if it cannot
open or parse the primary. When the primary is absent, Portcove checks the
backup's enabled entries and recorded order. A matching backup can stay in use
as-is. A malformed primary holds for review with both files preserved. If both
files are absent, the selected setup supplies the initial list. These fallback rules are verified in the pinned source and
Core fixtures. [Runtime list reader](https://github.com/N64Recomp/N64ModernRuntime/blob/df7e820d8c55e4fcb4616c210cbb2c01b25cd48c/librecomp/src/mods.cpp#L24-L36)

### Browsing reviewed GitHub mod releases

In Desktop, open the game's Mods view and choose **Browse mods on GitHub**.
The link opens the reviewed Releases page. The view shows the native ZIP setup
only when the game's active installed build binds the reviewed loader and has
a reviewed companion layout for the current platform. A game that is not
installed, or whose installed build predates the loader, keeps only the link.
Core decides this from the installed build's retained definition, not from the
current catalog definition.

Run `portcove --library PATH profile github-mods zelda64-recomp` to see the
randomizer releases recommended by Zelda64Recomp. With `--json`, the response
includes the repository, release and asset IDs and the published SHA-256 when
GitHub provides one.

For Windows x86-64 or Linux x86-64, download the intact ZIP from GitHub and use
**Install Mods** in a separate Zelda64Recompiled copy before starting the game.
That installer handles the extra native libraries in the ZIP. This route owns
its own mod updates and files. Portcove's managed setups still require separate
review and custody for those libraries. [Randomizer installation instructions](https://github.com/RecompRando/MMRecompRando#mod-installation)

To inspect a ZIP, run
`portcove --json profile github-mod-review PORT_ID RELEASE_ID ASSET_ID [ZIP]`.
Provide the path to an intact local ZIP, or let Portcove fetch the selected
GitHub asset privately. The review compares the ZIP with the published SHA-256 and reports the exact
mods and companion libraries for the selected platform. `native_import_offered`
is true only when the active installed build admits the platform and its
runtime meets every mod's minimum runtime version. Use the intact ZIP in
the upstream installer. The report cannot activate a Portcove setup.

### Browsing upstream-owned mod portals

Open **Mods** on the game page or run `portcove profile setups <port-id>`
to see the reviewed browser links for the current host. A game can offer these
links before it has an installed runtime or a managed mod setup. You choose,
install and update files outside Portcove.

Use **Edit mod websites** in Mods to add a website or hide one of the
automatic links. Portcove stores these choices for this game in the current
library. Use **Use automatic websites** to clear your choices and show the
latest accepted links. A generated Thunderstore website stays hidden when an
updated catalog supplies the same community through a different source.

To set the same choices from the CLI, get the current
`mod_portal_preferences.preferences.revision` from `profile setups --json`.
Pass the complete set of website choices to `profile set-mod-portals`.
Omit the website and all hide options to reset the choices.

```sh
portcove --library PATH profile set-mod-portals PORT_ID --expected-revision 0 --name "My community" --url https://mods.example.net/game
portcove --library PATH profile set-mod-portals PORT_ID --expected-revision 1
```

- Daggerfall Unity links to Nexus. Choose the matching game version and operating
  system. Follow the mod's instructions in a separate Daggerfall Unity copy.
  Place `.dfmod` files in `StreamingAssets/Mods`. [Daggerfall Workshop setup](https://www.dfworkshop.net/projects/daggerfall-unity/modding/)
- SM64 Co-op DX links to its community catalog. The game imports a compatible
  ZIP or Lua file when you drag it onto the game window. [CoopDX FAQ](https://mods.sm64coopdx.com/help/faq/)
- The UFO Defense and Terror from the Deep OpenXcom ports link to the OpenXcom
  communities on mod.io and Mod DB. Check the mod's original game and engine
  requirements before choosing a file. Some listings target a different engine
  variant. [OpenXcom community](https://github.com/OpenXcom/OpenXcom#mods) ·
  [OpenXcom on Mod DB](https://www.moddb.com/games/openxcom/mods)
- vkQuake and Ironwail link to Quaddicted. Check the project's compatibility notes and
  follow the author's setup in a separate Quake copy. [vkQuake compatibility](https://github.com/Novum/vkQuake)

On supported Windows and Linux routes for vkQuake and Ironwail, use
`portcove profile quaddicted PORT_ID` to see newest entries, or pass
`--search SEARCH` and `--page 2` to narrow or continue the results. Every page
Quaddicted holds is reachable; "may have more results" appears only when Quaddicted
returned a row beyond the current page. The
vkQuake route also offers Arcane Dimensions file notices via
`portcove profile mod-db-notices quake-vkquake`. These notices can include
patches and documentation. Use the source page to see its instructions.

Each port's `integration.mod_sources` catalog data declares its sources, their
authority and host platforms. Core checks the current catalog when it returns a
link or authorizes the desktop to open it. Browser routes supply no account,
download, package trust or managed-import capability.

### Browsing JakMods in OpenGOAL

Run `portcove --library PATH profile jakmods PORT_ID` for an OpenGOAL setup.
The command uses your current platform. To view builds for another supported
platform, pass `--platform`. Use `--json` for every listed release and build.

OpenGOAL Launcher owns installation, version selection and updates. Install the
base game in the launcher first. In **Settings > Mods**, add the source URL from
the result. To see mods for that game, open **Features > Mods**. External
projects link to their source for separate setup. [JakMods setup](https://jakmods.dev/#installation)

Download counts belong to one release asset. A missing count stays unknown.
Cached results show their last confirmed time. An unavailable feed without
cached data returns an error.

#### Replay the reviewed JakMods feed addition

For explicit Core acceptance, retain `static/mods.json` from the two upstream
revisions below. Save each file as its revision followed by `.json` in one
directory. Verify its SHA-256 before running the replay.

| Upstream revision                                                                                                       | SHA-256                                                            |
| ----------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| [8faab022](https://github.com/OpenGOAL-Mods/jakmods.dev/blob/8faab02231d48ab3246bbe9e57cd71741dfbe3ed/static/mods.json) | `f33e4d4242c7027730e9252e4b1e004cd3f1b43df3be21b8145f930bd5de9fcb` |
| [8cd96e1a](https://github.com/OpenGOAL-Mods/jakmods.dev/blob/8cd96e1a3557f5066de62e911d3eb8a59727834a/static/mods.json) | `4ecfa805b22bc999783cf42d7ca3a71ebb691c81ffa63ad4beabb76f0488560f` |

Set `PORTCOVE_JAKMODS_REPLAY` to that directory and run this command from the
repository root.

```sh
node scripts/run-rust-tests.mts --guard-command cargo test --locked -p portcove-core --lib jakmods::tests::real_before_and_served_feed_addition_appears_only_for_jak1 -- --ignored --exact
```

The replay checks the provider's real Bullet Hell addition and its game and
architecture scope. Routine CI uses deterministic provider fixtures.

### Installing from GameBanana and Thunderstore

```text
portcove --library PATH --json profile provider-browse PORT_ID [--page N] [--provider PROVIDER | --portal-source SOURCE_ID]
portcove --library PATH --json profile provider-project PORT_ID PROJECT_ID [--provider PROVIDER]
portcove --library PATH --json profile provider-plan PORT_ID PROFILE_ID PROJECT_ID FILE_ID [--provider PROVIDER] > plan.json
portcove --library PATH --json profile provider-apply PORT_ID PROFILE_ID plan.json --expected-plan SHA256 [--allow-mod-code] --yes
```

A port can offer more than one reviewed provider. Use `--provider gamebanana` or
`--provider thunderstore` to select a binding. Ship of Harkinian is bound to
GameBanana game 16121, where a mod is
a number and a file is a number. Zelda 64: Recompiled is bound to the Thunderstore
community `zelda-64-recompiled`, where a mod is `NAMESPACE-NAME` and a file is one
of its versions (`1.2.0`); Thunderstore offers no digest, so the computed SHA-256 is
the only byte identity, and a version Thunderstore no longer offers cannot be
installed. Thunderstore listings are read per community from its chunked listing
index, in Thunderstore's order. Verified chunks are kept and the parsed community is
reused while its chunks are unchanged, so a community of any size is read completely;
when a read stops early it fails as incomplete with the community link, and trying
again continues from the chunks already kept. Desktop names the reviewed mods that run
code and asks for permission to apply those exact files.

Desktop's **Mods** workspace uses the same reviewed bindings and exact file identities.
**Browse mods** searches, filters, and sorts the available catalog before paging.
When the provider supplies only part of a catalog, the count and results are labeled
as partial. **Installed mods** lists the applied packages in load order, including
disabled packages. Queued additions and edits stay separate until **Apply changes**.
**Review changes** binds the preview to the selected setup and base revision and
shows the combined order and overlaps. Applying publishes one successor, with
explicit permission for reviewed files that run code. A draft can queue as many
files as one setup holds under the
[supported setup contract](ARCHITECTURE.md#supported-setup-contract); the review
admits the package-store copy against free space before anything changes. The
draft keeps file choices and edits. Private download staging belongs to the
review and is discarded when the review closes. Setup history restores the selected revision's mods and retains
the setup's current save group.

`provider-browse` and `provider-project` only read. `provider-browse` lists one page
(20 mods; GameBanana's most downloaded first) of the bound game's mods and says
when more pages exist. Thunderstore's whole-community index has download and
package-count bounds; an oversized community response provides the provider's
browse URL. `provider-project` shows one mod's files or versions
with the IDs `provider-plan` takes, refusing a mod from another game. Provider text is
sanitized presentation data: names, popularity and version labels never establish
compatibility, and a `stale` result is earlier data from an outage.

Use `--portal-source SOURCE_ID` for an exact GameBanana game or Thunderstore
community shown in the port's mod websites. Desktop offers the same browse action
in Mods, including for listings without a setup. It opens projects in the provider's
website after checking their game or community. The descriptive source does not
grant package or installation permissions.

`provider-plan` needs a reviewed binding and a current provider observation; cached
data from an outage never produces a plan. Missing, null, or malformed eligibility
flags leave the provider status unknown. Inspect the provider's project page and
refresh the listing before reviewing that package or update. The plan refuses
another game's project, an obsolete or archived file and a file the provider's scan reports as infected, and it
checks a GameBanana file's type before downloading (a Thunderstore version is always
a zip). It downloads privately (following only the
provider's own hosts, enforcing the declared size), unwraps only the loader's package
members (`.o2r`/`.otr`, or `.nrm`) from a zip wrapper, inspects them without
executing anything, and reports replacements and asset-path conflicts against the
profile's enabled packages. Recomp members are reviewed as local installs are: named
by manifest mod ID, another game's mod refused, and each member's `runs_code` lists
the code it would run; their entries are not compared for conflicts, because which of
two Recomp mods wins is not established. The plan binds the
computed SHA-256 of the actual bytes. The provider's MD5 and scan results are shown
as unverified claims. A displayed version label does not identify bytes; the file ID
and computed digest do.

For Thunderstore, the selected version and its exact declared provider
dependencies form one reviewed installation. Each wrapper's bounded root
manifest must agree with the exact listing. The plan lists each wrapper's
coordinate, computed digest and complete native member set. It refuses missing
or ambiguous versions, incompatible version requests, cycles and wrappers with
no supported packages. A native filename, installed label or bundled mod cannot
stand in for an exact provider wrapper. The closure is resolved completely; its
only size bound is the 4,096-package
[setup contract](ARCHITECTURE.md#supported-setup-contract). Each wrapper has its
own download and extraction budget and is admitted against free space before
download, and the combined closure receives one confirmation. Any newly
reviewed mod code in that closure requires explicit permission.

A Thunderstore `provider-plan` now includes the complete `wrappers` review,
including a single-wrapper plan. Keep the whole plan for `provider-apply`.
Dropping its wrapper or file-observation fields changes the plan digest. A
Thunderstore plan prepared without wrapper review needs a fresh review before
it can install. The encoding of GameBanana plans still omits
Thunderstore-specific fields.

An enabled dependant requires every recorded member of its exact provider
dependencies to stay enabled. Disable the dependant before disabling or removing
a required member. An automatic update reuses an unchanged dependency set only
when every previously reviewed member is still exact and enabled. It stages the
new root file privately. A changed dependency graph, missing member, or new
code waits for review.

Library database schema 63 requires Desktop and CLI versions that preserve exact
provider dependencies. Close older clients before the first open by a newer
client. The upgrade preserves existing revisions and player files.

`portcove --library PATH --json profile provider-updates PORT_ID PROFILE_ID` is
read-only. For each installed provider package it reports `current`, `newer_files`
(with candidate file IDs in ascending order), `installed_file_removed` or
`unavailable`. `version_changed: false` with `newer_files` means files changed under
an unchanged version label. Several candidates are an ambiguous choice and are never
resolved by name; an outage reports `unavailable`, never "no update".

`provider-apply` takes the saved plan and its `plan_sha256`, asks for confirmation
(or `--yes`), and installs exactly the reviewed bytes under a one-use authorization.
A plan whose members run code is refused as `usage` unless `--allow-mod-code` is
given; then consent is recorded for exactly those members' reviewed digests, as for
`install-package --allow-mod-code`.
Altered staged bytes, a tampered plan or a newer profile revision that changed more
than the mod order refuse without changing anything. Reviewed-but-unapplied staging older than a day is removed at the next review or
when the game's setups are read, and Desktop discards a review it leaves.

### Recipes

```text
portcove --library PATH --json profile recipe-export PORT_ID PROFILE_ID [--revision N] > recipe.json
portcove --library PATH --json profile recipe-inspect recipe.json
portcove --library PATH --json profile recipe-plan recipe.json
portcove --library PATH --json profile recipe-acquire recipe.json REVIEW_PROFILE NATIVE_ID > acquisition.json
portcove --library PATH --json profile recipe-plan recipe.json --acquisition acquisition.json
portcove --library PATH --json profile recipe-apply recipe.json --name NAME --expected-plan SHA256 --acquisition acquisition.json --yes
portcove --library PATH --json profile recipe-discard acquisition.json
```

A recipe records a profile revision's runtime artifact, runtime and definition
identities, original inputs, and packages with
their provider coordinates, enabled state, dependency requirements and typed
orderings. It never contains original game files, credentials, private machine
paths, local profile or install IDs, saves or arbitrary settings, and always lists what it
cannot reproduce. A recipe is untrusted data and grants no URL, path, script,
acquisition or execution authority. Format 2 carries exact provider dependencies and supported settings. Format 3
also records each original's content and
stored representation by SHA-256 and size, including its observed identity
when the setup recorded one. Formats 1 and 2 remain readable and identify
originals by content. When multiple saved instances match a recipe without
enough identity to distinguish them, ask for a new recipe that names the exact
original.

On reviewed Zelda64Recomp builds, supervised play captures exact declared numeric
ranges and choices for enabled, managed packages. Profile recovery restores
those recorded values using the same package’s declaration and keeps newer
progress. Recomp recipes can share these typed values. Free-form text, unknown
keys and files, unrelated built-ins, and ordinary preferences stay in the
profile’s mutable native data. For a supported option a malformed live value
holds reconciliation and lists the affected setting for review.

`recipe-inspect` is local: no provider account, no network, bounded to 32 MiB
and to the [supported setup contract](ARCHITECTURE.md#supported-setup-contract)
of 4,096 packages. It
refuses unknown fields at any depth, duplicate keys, an unsupported future format, a
forged identity digest, unsafe package names, missing dependencies and dependency
cycles. Export applies the same rules, so a profile with, for example, an enabled
package whose requirement is disabled must be fixed before it can be shared; the
refusal names the reason.
`recipe-plan` checks local inputs offline. Exact verified inputs are `available`.
A missing runtime or package is `unavailable` in this local review. When a
missing package names a complete file reference for a reviewed provider, the
detail gives the exact project and file. Choose Check provider in Desktop or run
`recipe-acquire` against the named package and an existing setup for the same game.
The private review checks the exact downloaded package name, size, digest and
loader identity. Supply the resulting JSON to `recipe-plan` and `recipe-apply` using
a repeatable `--acquisition`. Earlier results can also be supplied to
`recipe-acquire` to reuse a previously checked wrapper. A recipe review has no
count or combined-size limit of its own: each provider file is admitted against
free space, and Desktop's Check the provider for every missing mod stages the
missing packages in bounded steps until none remain. Each staged package is
recorded beside its private staging, so `recipe-plan`, `recipe-apply` and
Desktop's next review of the same recipe resume with the packages already
checked, also after a restart. Each provider file's plan is recorded and held
in the review once, however many recipe packages it supplies, and a review whose
provider plans would exceed 64 MiB is refused with that reason. Using a review
keeps its staging from the daily cleanup of abandoned staging; a review with
recorded steps that nobody reopens is removed after 30 days. A staged package whose bytes changed is released when apply finds it
and shows as missing again. Close the Desktop review or run `recipe-discard` to
release private staging. For originals, register the
lawful local input in the game's existing setup workflow and inspect again.
The plan also holds for a different platform, an original requirement the game
does not use, or an unregistered, unreadable or changed original. The plan
checks registered originals against the matched installation's retained rules.
In Desktop, open Setups and mods to export or open a recipe. The review lists
the exact inputs already present and those still needed. A ready review creates
a named setup with its own fresh progress. Desktop preserves the exact native
plan through review and import, including numeric settings, and shows supported
setting values without JavaScript rounding.
The imported setup starts with Review updates. Enable automatic updates
separately in the destination library.

`recipe-apply` checks every exact input in local storage or private staging, asks
for confirmation, and recomputes the reviewed plan under the source and port
locks. For the exact packages shown as needing permission, use the separate
Desktop choice or `--allow-mod-code`. Portcove keeps provider provenance backed
by a matching acquisition or prior evidence for the same file name and bytes.
Re-exporting an earlier recipe with an original adds verified storage identity in
format 3. Same-format round trips with all exact, supported inputs preserve
resolved identity. Gameplay and save compatibility require separate evidence.

#### Review a local mod file

Use Add mod file in Desktop to review an exact archive before installing it.
The review shows its native filename, replacements, shared assets when that
comparison is supported, required packages, and any exact code permission.
The setup list shows the game version and marks a held runtime. To return
to an empty Default setup, choose Switch to clean play, then start the game
from its regular Play action. Find mods can filter the current listing page
by project, version or submitter. The project shows provider attribution and
separates archived files from current variants.

The versioned CLI offers the same exact local package review:

```text
portcove --library PATH --json profile package-plan PORT_ID PROFILE_ID FILE --expected-revision NUMBER
portcove --library PATH --json profile package-apply PORT_ID PROFILE_ID FILE --expected-plan SHA256 --yes
```

Apply checks the file again under the port lock. If the review requests
permission for the exact package's code, apply also requires
`--allow-mod-code`. A reviewed replacement preserves its previous enabled
state. Package store contents remain available to setup history.

For Daggerfall Unity, select the original release ZIP for your platform or
its original `.dfmod` file. A ZIP must contain a single `Mods/*.dfmod` bundle.
If the ZIP changes after review, review it again before applying.
Portcove accepts only the reviewed data-only texture bundle format and
requires a compatible managed Windows or Linux runtime in its existing
`Portable.txt` mode. The review covers the `v1.1.1-cve-2025` packages.
An ordinarily accepted package from the same repository may also qualify when
its complete immutable runtime payload matches the reviewed platform payload.
Nexus account registration is independent of this local file path.

Portcove checks the exact package, native filename, title and GUID. Executable
code, unsupported bundle contents and unresolved loader identities are
refused. Setup changes preserve unfamiliar files and directories in Mods and
require review before proceeding. Portcove deploys the selected owned files and
leaves the game's own enabled state and order settings to Daggerfall Unity.
If an optional dependency is also enabled, Portcove holds the change until that
combination has reviewed ordering behavior. Before switching or restoring a setup,
close any copy of Daggerfall Unity you started outside Portcove and let it
finish saving.

#### Unattended updates

`profile policy PORT_ID PROFILE_ID automatic-eligible` lets the standing pass
(`games setup-ready`) install a newer provider file for that setup without asking
again. While Desktop is open, the shared pass runs after the library opens,
when the library changes (including a supervised game exit), after a mod setup
change or a current provider project refresh, and every 15 minutes. A deferred
update gets one earlier retry after 30 seconds. The CLI can run the pass with
`games setup-ready`. Setups with the other policies (`review-updates`, the default,
and `keep-current`) are never contacted. Each pass checks for updates again, plans
the newer file with the same checks as `provider-plan`, and verifies the policy
and exact setup revision under the port lock before applying the plan.

Updates are decided per installed provider file. One is applied only when the
observation is current, the provider offers exactly one newer file (for Thunderstore,
whose versions form one line, the highest of the versions published after and
numbered above the installed one), every mod from
the installed file is on, the newer file contains exactly the same mods, and no
asset that two enabled mods both change gets a different winner (an overlap that
already exists and stays the same does not hold an update). Several newer GameBanana files, a
mod that is off and an obsolete project are held before anything is downloaded.
Results are reported in `mod_updates`, one per installed file:

- `applied`: the newer file is the setup's next revision. The earlier revision,
  with the earlier file, stays recoverable; saves and settings are not touched.
- `held`: it needs the player's review (for example the newer file adds or drops a
  mod, changes which mod wins an asset, or contains a mod that runs code, which
  always waits for the player's consent); nothing changed and its staging is
  discarded. A hold found by comparing the newer file with the setup is remembered
  for that setup revision and the candidate's observed file details. A change to
  the revision, the candidate ID, or reported file details such as size causes
  a new check. Exact byte inspection still governs any update.
- `deferred`: something temporary, such as the game running, another change in
  progress, or files in the live `mods` folder the setup did not add, prevented it;
  this is checked before downloading, and the next pass tries again.
- `unavailable`: whether an update exists could not be established; never reported
  as "no update".

Whether a newer file suits the setup's game build is not assessed by the provider
or by Portcove (UNKNOWN). `profile setups` reports `held_updates`: the remembered
holds for each setup's current revision, only while its policy is
`automatic-eligible`, with the setup's affected mods, the candidate file and the
reason. A new revision of the setup, another outcome for that installed file (other than
a deferral or an outage), or changed provider file details replace or end a hold.
Portcove clears the remembered holds if their count reaches 256.

`profile setups` also reports the last automatic check for each setup with automatic
updates. It records the time, affected mods and the result, including a current
provider response that offered no newer file. These results remain available when
reopening the library. An outage or a deferral is never shown as current. If the
game setup queue cannot be read, `games setup-ready` returns a partial success
with `game_setup_unavailable` and still checks automatic mods. Consumers must
check that field before treating empty game work as a completed game assessment.
Earlier clients returned an error for that queue failure before checking mods. The
`profile setups` field `last_automatic_checks` may be absent when there is no
receipt to show. It provides status for review and grants no update permission.
When the stored results of the last automatic pass cannot be read in full,
`last_automatic_checks_incomplete` is `true` and the text output says so; the
next automatic pass records them again.

In Desktop, use **Setups and mods** to choose the current setup's mod update
policy or check for a newer file. An explicit check reads provider metadata and
lets you open the project's files for review. An automatic update that needs a
decision stays held until an eligible plan can be applied or you review the
provider's exact files.

Library metadata schema 6 carries profiles, revisions and the selected profile.
Schema 11 also carries historical profile revisions whose runtime offers were
retired, while requiring the current and selected revisions to stay retained.
Export uses schema 11 when a profile has a retired recovery build. Import checks
each profile against its retained reference before writing. Precedence between packages that provide the same
asset path (`asset-override` ordering) follows the supplied order, last wins (see
[the game's own mod list](#the-games-own-mod-list)).

## Retained builds and setup references

A setup reference protects one already accepted local managed build from cleanup.
Use a stable `SETUP_ID` supplied by the consuming setup or profile; it is separate
from a display name, game-file profile, installation path, and the currently
active build. This interface supplies the retention component for later profile
management. It does not create mod profiles or select a launch target.

Inspect the local inventory and resolve an existing reference:

```text
portcove --library PATH --json installation retained PORT_ID
portcove --library PATH --json installation reference PORT_ID SETUP_ID
```

`installation.retained` returns `RetainedBuildInventory`: registered local build
records, active/previous flags, setup IDs in `retained_by`, and current resolutions
of saved references. `installation.reference` returns `RetainedBuildResolution`.
The saved identity binds the exact install and port IDs, artifact, immutable
manifest, selected executable, installed contract, target platform, and any
separately recorded runtime and definition selection. Version labels cannot
substitute for those identities.

Availability is `verified`, `missing`, `changed`, `held`, or `unavailable`. A
resolution keeps the saved reference and reports its precise `gap` even when its
bytes are missing or current policy prevents use. `verified` describes the local
verification observation; ordinary launch and preparation still apply their
current checks. Neither inventory nor resolution downloads a replacement or
substitutes the current active build. Local retention makes no promise that an
upstream server still offers the release or that it can be downloaded again.

### Review and bind a retained build

Select the exact `INSTALL_ID` from the inventory and review the complete binding:

```text
portcove --library PATH --json installation reference-plan PORT_ID SETUP_ID INSTALL_ID
portcove --library PATH --json installation reference-bind PORT_ID SETUP_ID INSTALL_ID --expected-preview SHA256 --yes
```

`installation.reference-plan` returns `RetainedBuildBindingPreview`, including the
verified build identity, any previous reference for this setup, and
`preview_sha256`. Pass that complete fingerprint as `--expected-preview` only
after reviewing the proposed change. `--yes` confirms the action; it does not
replace the fingerprint. Without `--yes`, the human CLI asks for confirmation;
`--non-interactive` refuses an unconfirmed change.

Binding issues and consumes Core's existing one-use authorization within the same
process. Core rechecks the exact inputs and previous reference under the port
lock, then publishes the reference atomically. A stale review requires a new
plan. Each binding advances the saved reference revision, so restoring a prior
build does not revive an older review. Rebinding a setup changes only its own
reference. The default installation
can advance independently while another setup keeps its exact build protected.
Binding does not activate a build, change source ownership, or copy saved data.

### Earlier builds stay offered for recovery

Rebinding a setup to a different build does not drop the build it used before.
The superseded build becomes an offered recovery revision in the reference's
`history`, keeps its runtime bytes protected from cleanup, refresh and port
removal, and is listed under `offered_by` in `installation.retained`. Binding an
offered build again promotes it back to current instead of duplicating it. A
setup offers up to 16 earlier builds. Binding a further build retires the oldest
offer that the selected setup does not use, as a deliberate retention policy:
`installation.reference-plan` lists it under `retires`, the review fingerprint
covers it, binding refuses if the retired set differs from the review, and the
build stays registered and re-bindable. The retired build stays named by every
setup revision that used it, and `installation.reference` lists each retirement
under `retired` with its reason.

```text
portcove --library PATH --json installation reference PORT_ID SETUP_ID
portcove --library PATH --json installation reference-retire-plan PORT_ID SETUP_ID REVISION
portcove --library PATH --json installation reference-retire PORT_ID SETUP_ID REVISION --expected-preview SHA256 --yes
```

`installation.reference` reports each offered revision's current availability
under `history`. Retirement uses the same review-and-consent model as reference
removal and is bound to the reviewed revision and the setup's current binding
revision. It removes one offer for that setup. The runtime files and player data
stay on disk, and other setups keep their references. Desktop offers the same
review under Retained game versions in Setups and mods. The confirmation
identifies the exact recovery offer and changes only retention metadata.

### Review and remove a setup reference

```text
portcove --library PATH --json installation reference-removal-plan PORT_ID SETUP_ID
portcove --library PATH --json installation reference-remove PORT_ID SETUP_ID --expected-preview SHA256 --yes
```

`installation.reference-removal-plan` returns `RetainedBuildRemovalPreview`, which
binds the complete saved reference and `preview_sha256`. Removal requires the
same fingerprint and confirmation rules as binding. The success result is the
removed `RetainedBuildReference` snapshot. Removal releases this setup's cleanup
protection; it does not delete build files or player data. Other references,
active sessions, active selection, and unfinished lifecycle work retain their
existing protections. Missing or held build bytes do not erase the reference or
prevent its explicit removal when the operation's locking and lifecycle checks
permit it.

Inspection and review commands use read-only Core startup. Binding, removal
and retirement use ordinary recovering startup and accept CLI cancellation
signals before durable publication. After interruption or lost output, read
`installation reference` or `installation retained` to establish the saved
outcome before obtaining another review.

JSON command names are `installation.retained`, `installation.reference`,
`installation.reference-plan`, `installation.reference-bind`,
`installation.reference-removal-plan`, `installation.reference-remove`,
`installation.reference-retire-plan`, and `installation.reference-retire`.
Each command also supports JSONL's terminal result envelope. `schema export`
includes `retained_build_inventory`, `retained_build_reference`,
`retained_build_resolution`, `retained_build_binding_preview`,
`retained_build_removal_preview`, and `retained_build_retirement_preview` in both
input and output directions. The retirement result has the same shape as the
preview's `revision` member. Check the
selected CLI's capabilities and schemas before using this maintained-source
contract with a released binary.

### Reclaim superseded installed versions

```text
portcove --library PATH --json installation generations PORT_ID
portcove --library PATH --json installation reclaim-plan PORT_ID
portcove --library PATH --json installation reclaim PORT_ID --expected-plan SHA256 --yes
portcove --library PATH --json installation reclaim-abandon PORT_ID --expected-plan SHA256 --yes
portcove --library PATH --json installation reclaim-abandon PORT_ID --expected-plan SHA256 --release-unrestored --yes
```

`installation.generations` returns `InstallationGenerationInventory`: every
registered managed installation of the port, its regular-file bytes and file
count on disk, whether it is reclaimable, and each `holds[]` reason that keeps
it. `installation.reclaim-plan` returns `InstallationReclamationPlan`: the exact
generations `reclaim` would remove (install record, resolved folder, bytes and
file count), the full inventory and `plan_sha256`. Both only read.

Core reuses the existing protections and adds no retention authority. A
generation is kept (`hold`) when it is `active`, `previous` (the rollback
target), `staged`, a setup's current build (`setup_reference`), a setup's
offered recovery build (`recovery_offer`, which includes Default's offers), the
selected setup's build (`selected_setup`), or the source of a pending carry
(`carry_pending`). Every generation is kept while the port has unfinished
lifecycle journals (`lifecycle_work_pending`), a running or collecting game
(`launch_session`), an interrupted setup switch (`setup_switch_pending`), a
pending mod-file preservation (`file_preservation_pending`) or an interrupted
cleanup (`reclamation_pending`). A folder is also kept when it is outside the
managed versions folder and every owned game output folder or overlaps another
registered folder (`not_portcove_owned`), holds any file its verified manifest
does not list, for every adapter and including the game's mutable and generated
paths, such as saves and settings (`player_files_present`), holds preparation
recovery data (`recovery_data_present`), contains changed shipped files, links
or special files or cannot be verified (`unclassified_contents`), or is already
`missing`. Only a generation no other protection keeps gets this full manifest
check, so kept versions are measured but not hashed. Player data under the
library's user folder, saves, backups, original game files and external
registrations are never part of a plan.

Retired recovery offers deliberately do not keep an installation. Only a setup's
current build and the offers it still makes protect one; once the retention
policy or the player retires an offer, that build is reclaimable when nothing
else holds it. Earlier setup revisions that used it stay inspectable history, as
retirement already describes, but recovering one of them after the cleanup needs
that version installed again.

`installation reclaim` issues Core's one-use consent for the reviewed
`--expected-plan`, then applies exactly that plan under the port lock. Core
recomputes the plan there and refuses with `conflict`, changing nothing, when
any installation, selection, reference, journal, session or measured folder
changed. `--yes` confirms without a prompt; `--non-interactive` refuses an
unconfirmed cleanup. An empty plan is refused.

Apply first records the plan in the library's recovery folder, moves each
folder into the same quarantine area port removal uses, deletes the reviewed
installation records in one transaction that rechecks every protection, then
deletes the quarantine. If a protection appeared, it moves every folder back and
drops the record. Any failure after the record is written reports
`recovery_required`. After an interruption, `installation.generations` and the
port's status report `pending_reclamation`: the plan SHA-256 and, for each
planned installation, whether its folder is `quarantined` and whether its
record is already removed (`record_removed`). `reclaim-plan` returns that same
plan with `resumes_interrupted: true`. Until it finishes, Core refuses with
`conflict` and `pending_plan_sha256` (changing nothing) to roll back, activate a
staged version, stage or activate an install or update, publish a prepared
copy, bind or advance a setup, switch setups, or remove the port, and refuses to
launch an installation in that plan. Relocating the game's output folder,
changing archive data and moving the library wait too. The active version stays
playable. Run `installation reclaim` with that plan to finish the cleanup
(`resumed: true`). Before it moves or deletes anything, a resume measures and
re-verifies every planned folder still registered, wherever it is now, against
the record. If any differs, for example because a game kept running from it and
saved there, it moves every folder back, drops the record and refuses with
`no_changes`; review again. Startup does not resume it automatically yet.

If a resume cannot continue (a planned record changed, or a folder is missing or
present twice), it reports `recovery_required` and keeps the record. Cancel the
cleanup with `installation reclaim-abandon`
(`installation.reclaim-abandon`, result `InstallationReclamationAbandonment`):
under the port lock it moves each quarantined folder whose installation is still
registered back, lists every installation it could not put back in
`unrestored` with where its files are, removes empty quarantine folders and
clears the record. It never deletes files. A version whose record the
interrupted cleanup already removed is listed as unrestored with its quarantined
location. Cancelling refuses with a conflict, and keeps the record, in two cases:

- When every planned record is already removed, the remaining step only deletes
  the moved folders, so finish with `installation reclaim`.
- When a still-registered version could not be moved back and its files may
  remain, the refusal is `recovery_required`, with an `unrestored` detail giving
  the cause for each version. Examples are an offline drive or a folder that
  exists at both the original and the moved location. Run the cancel again once
  the cause is fixed. If the cause cannot be fixed, `--release-unrestored` with the exact
  `--expected-plan` ends the cleanup anyway, including after the database step.
  It deletes no files. Versions it moved back stay installed. Every other
  reviewed version stops being listed: its row is removed in one transaction
  that rechecks every protection, as apply does, and release refuses if one
  appeared, naming every held version. A row that another client changed
  after review stays listed and is reported as changed; its listed folder may
  then not hold that version's files, which stay at the reported path. Each version is
  reported with where its files are, or with no path when the location cannot
  be resolved. Moved-aside files under the library's `recovery/` folder are
  reported only in this result, so keep it until you have moved or deleted
  them.

A folder missing from both locations does not hold the record. The record's
`operation_id` must be the canonical UUID Core wrote; any other value makes the
record unreadable, so it never names a folder to delete. A cleanup record Portcove cannot read holds only that port: status and
inventory report it under `pending_reclamation.problem`, and
`reclaim-abandon` without `--expected-plan` moves it aside, reported as
`preserved_record`. Doctor's repair plan lists a moved-aside version as a
pending cleanup rather than stale metadata. Applying a plan that already completed
returns its recorded `InstallationReclamationResult` with `replayed: true` and
removes nothing else. The record keeps only the latest plan per port.

JSON command names are `installation.generations`, `installation.reclaim-plan`,
`installation.reclaim` and `installation.reclaim-abandon`. In human mode,
`installation reclaim` shows the expected plan, including a recorded one it
resumes or replays. `schema export` includes
`installation_generation_inventory`, `installation_reclamation_plan`,
`installation_reclamation_result` and `installation_reclamation_abandonment`,
and `PortStatus` gains the optional
`pending_reclamation` field. These are additive: the commands, schemas and field
keep API schema 101, so check `capabilities` for `installation.reclaim` rather
than the version. Desktop does not offer this cleanup yet, and
Portcove applies no automatic retention policy to installed versions; both are
follow-ups.

## Move from another launcher

`launcher-library inspect` reads a GitHub Launcher or Quiver library and lists
what Portcove can copy. It only reads. The other launcher's settings, library
file and installation folders stay unchanged, and nothing is copied or
registered until you run the existing reviewed `adopt` command for one entry.

```text
portcove --json launcher-library inspect --launcher quiver DATA_ROOT
portcove --json launcher-library inspect --launcher github-launcher DATA_ROOT --apps-root APPS_FOLDER
```

`DATA_ROOT` is the launcher's data folder: the one holding `apps.json` (or
legacy `games.json`) and `settings.json`. For GitHub Launcher that is the
launcher's own folder; Quiver's location depends on how it was installed, so
Portcove does not guess it. Use `--apps-root` when the apps folder moved since
the launcher last saved it.

The `launcher-library.inspect` result is `LauncherLibraryInventory`
(`schema export` key `launcher_library_inventory`). It records the launcher, the
upstream `format_revision` this reader implements, the library file, the apps
folder and where it came from (`settings`, `default`, `override` or
`unresolved`), each entry, skipped entries and an `inventory_sha256`
fingerprint. Each entry has one `status`:

| Status                 | Meaning                                                                                                          |
| ---------------------- | ---------------------------------------------------------------------------------------------------------------- |
| `ready-to-review`      | One catalog port's declared executable is present; `adopt_port_id` names it.                                     |
| `ambiguous`            | Several catalog ports match the files; choose one with `adopt --port`.                                           |
| `not-in-catalog`       | No catalog port uses the entry's upstream repository, or it has none.                                            |
| `unrecognized-files`   | The repository matches, but the declared executable is not present.                                              |
| `adoption-unsupported` | The port matches, but its route forbids copying an existing installation.                                        |
| `not-installed`        | The launcher lists the app, but its folder is missing.                                                           |
| `unsafe-path`          | A relative, traversing, symlinked, non-local, non-folder, unreadable or unresolvable location was not inspected. |
| `duplicate`            | An earlier entry already lists the same app and folder.                                                          |

Matching uses the catalog's reviewed upstream repository and the presence of
Portcove's declared executable; it does not compare file contents, so a modified
installation can still be ready to review. `adopt` then reviews the exact copy
plan. A different app naming an earlier entry's folder keeps its own status and
reports `shares_folder_with`. The human summary prints the `adopt` command with
the folder single-quoted for pasting into PowerShell or a POSIX shell (not
cmd.exe); JSON consumers combine `install_path` and `adopt_port_id`
themselves. Launcher names, `preferredVersion`, `version.txt`,
`selected_executable.txt` and Quiver `.quiver-mods.json` records are reported as
untrusted hints; they never establish authenticity, a version, save
compatibility or mod ownership. Mods are listed, not activated. Only `AppsPath`
is read from `settings.json`; tokens and other launcher settings are ignored.
Paths taken from launcher metadata (`AppsPath`, `installPath`) must be absolute
drive-letter paths on Windows or absolute paths elsewhere: UNC network shares and
device paths are not contacted. A drive letter the player mapped to a network
share still counts as a drive. `--apps-root` remains the player's explicit
choice. Per-app Linux runner, Wine
prefix, Proton path and custom launch commands are listed in
`not_carried_over`; they never become Portcove launch arguments.
`user_data_paths` lists declared saves and settings found in a ready folder; the
`adopt` review still decides what is copied.

Inputs are bounded: library files over 8 MiB or with more than 4096 entries,
invalid JSON and unrecognized library shapes are refused. Entries with
unexpected value types or unsupported Quiver repository sources are listed in
`skipped_entries`. Supported formats are GitHub Launcher
`6e62a967cb37a2106b0420dc47375ee83cac41d3` and Quiver v3.5.1
`66c45cbe2779818791948c7bd769d388e3a47b44`, including root-array, `apps` and
legacy `standard`/`experimental`/`custom` shapes. These are source-format
observations, not tests against every launcher release. A UTF-8 byte-order mark
is accepted; other encodings are refused. GitHub Launcher itself keeps only the
first entry per repository, while Portcove lists each distinct folder. Desktop
offers the same read-only list in **Copy an existing installation** under
**Moving from GitHub Launcher or Quiver?**; choosing an app opens that dialog's
ordinary copy review for its folder, one app at a time.

### Copy several launcher apps at once

`launcher-library adopt` reviews several matched apps as one batch and copies
them after one confirmation:

```text
portcove launcher-library adopt --launcher quiver DATA_ROOT
portcove --json --non-interactive launcher-library adopt --launcher github-launcher DATA_ROOT --app "Game A" --app "Game B" --yes
```

Without `--app`, the batch holds every `ready-to-review` app, leaving out one
that repeats a folder or game already in the batch (human output names it so
it can be copied separately with `--app`; JSON output does not list it); an app that cannot be reviewed refuses the whole batch, so
name the others with `--app`. `--app` selects by
launcher name or folder name (ignoring `duplicate` entries) and refuses an unknown, ambiguous or not-ready
app. A batch holds at most 32 installations, each folder once and each game
once. The review is the ordinary adoption review of every app, shown together:
files, size, managed destination, the current active version that stays
installed, saved files copied in (and, when Portcove already holds saved files
for that game, that matching ones are replaced with no backup first), and
unsupported items left in the original. One consent binds the reviewed
`batch_sha256`. The human output shows this review before asking; like `adopt`,
JSON output with `--yes` confirms without printing it, so JSON callers should
inspect the apps first with `launcher-library inspect`.

After consent, each app is reviewed again just before it is copied. An app whose
folder or destination changed is reported `changed` and not copied; an app
whose ordinary adoption fails is reported `failed`. Each copy is the same
journaled adoption as `adopt`, so other apps are unaffected and interrupted
work follows the ordinary adoption recovery. The `launcher-library.adopt`
result (`adoption_batch_result`) lists every app's outcome. Originals and the
launcher's files are never modified. The command succeeds when the batch ran,
even if some apps were not copied; each app's `outcome` is authoritative. Copied
apps stay listed as ready, so review the rest by naming them with `--app`; the
human result prints that command.

## Reviewed first installation

API schema 57 adds the optional `installation.review` capability. Register
original files separately, then use `installation plan PORT_ID --json` to read
`GameInstallPlan`: the resolved version/artifact, download bytes, registered
source requirements, managed versions folder, saved-data location and
`plan_sha256`. The plan is read-only and does not download game bytes.
When reusing staged or retained bytes, `selected_install` identifies the actual
copy, its path and stored version/channel; future output placement is not its
activation destination. Reuse does not download the resolved artifact again.

After reviewing those consequences, use `installation run PORT_ID
--expected-plan SHA256 --yes --jsonl`. The executing CLI issues and consumes
core's ordinary one-use authorization in the same process. Core re-resolves the
review under the port lock and refuses changed release/runtime, channel,
destination, definition, registered inputs or retained installation state.
Capacity and actual source/destination safety remain execution checks. A
download refuses missing source/BIOS registration instead of discovering an
unreviewed inbox input. Verified retained reuse needs no new source registration.
A changed plan requires another review; cancellation may retain private work for
existing recovery. No source/BIOS/output overrides are accepted on this route.

This route activates a first managed installation. An active installation
requires separate setup, Play or explicit update; it cannot become an update
through first-install consent. Existing `install`, `ensure` and `update`
commands retain their contracts. `ensure` still reuses a ready active version
without resolving the latest upstream release.

When a Windows x64 Stable definition offers a reviewed package choice, pass
the same `--package ID` to `installation plan` and `installation run`. The
preview records the choice and exact asset. A changed choice or package proof
requires a new preview. A successful installation keeps the choice for later
updates. A newer package with a missing or ambiguous saved choice leaves the
installed copy available for Play. Omitting `--package` uses the ordinary
selection rules.

### Shared-directory external runtimes (API 73)

API 73 adds the closed `smb1r-1.1-stable-windows` shared-data contract.
The registration preview binds the effective APPDATA/SMB1R directory and current
Windows account. Its `local_fallback_path` is null and
`local_fallback_present` is false. The existing ReGaiden file contract still
returns its fallback path. Unknown or inconsistent variants must be refused.
Review this directory separately and supply `--acknowledge-shared-preferences`
with the exact preview digest; ordinary `--yes` does not grant shared writes.

This non-owning route uses the exact five-file stock Windows 1.1-stable tree,
fixed `--disable-mods` arguments and no portable marker. The game can share
settings, saves, custom data and original files with other copies, regenerate
or trash caches and prune logs. Portcove never seeds, owns, migrates, updates,
backs up, restores or deletes that directory. Registration removal preserves it.
Manually copy the recognized Super Mario Bros. (World) original to
`baserom.nes` in the reviewed directory. Existing `settings.cfg` must be
bounded ordinary data without Godot object/resource constructors; Core checks
this and the original before launch and immediately before spawning. Missing or
unsafe settings yield `preparation_required` without offering Core setup.
Unsafe shared loader metadata or aliases fail existing registration-safety checks.
This is an execution admission check, not a sandbox or lock against other apps.

For SMB1R, this limited route accepts only vanilla BaseAssets. Shared Godot
loader sidecars, custom levels/autosaves, blueprints, custom-character files
and extra resource packs are refused without changes. Their empty directories
may remain. Generated BaseAssets PNGs and its root pack_info.json remain mutable.
Existing visuals.resource_packs must select only BaseAssets. Move unreviewed
inputs elsewhere manually before using this route. Import/editor workflows are
outside this offered route; independently importing files while the game runs
is outside Core admission and its checks are not a sandbox.

## Current specialized routes

### Managed ReGaiden preferences (API 77)

API 77 adds the closed managed ReGaiden shared-preferences review. Register the
supported original, run `installation plan resident-evil-gaiden-recomp`, then pass
its exact `--expected-plan` and `--acknowledge-shared-preferences` to
`installation run`. Ordinary `--yes` does not acknowledge this scope. See
[ownership and changed-account recovery](reference/managed-regaiden.md). Existing
prepared registrations retain their non-owning contract. Local saves/settings
remain managed; the resolved account-wide preferences file is never owned or
included in backup/restore. For API 77, the reference client requires explicit
confirmation before transmitting the acknowledgment. Check its
[current compatibility table](../integrations/playnite/README.md#compatibility-and-use)
before using the client with another CLI.

### Retired custom source creation

New custom cartridge creation is retired, including API78's private CVLoD source
recipe. Existing managed runtimes retain their original launch, data and recovery
contracts without requiring the compiler that created them. New Yoshi, Dr. Mario
NES, EarthBound, Render96 and Gundam routes use explicit existing-installation
registration. CVLoD continues to offer official upstream packages at its recorded
qualification scope. See [compatibility and retirement](reference/upstream-first-compatibility.md).

### Managed Dark Forces

For managed Dark Forces on Windows, register the complete reviewed installed-data
folder or ZIP with
`portcove source add dark-forces-pc-complete-installed-data PATH`, then use the ordinary
reviewed installation and launch commands. The full source check validates all
48 relative members; quick file-filter refresh remains `NotChecked`. Existing
prepared registrations retain their non-owning route. See
[managed Dark Forces setup](reference/managed-tfe.md), including manual
preservation when `.tfe-preparation` recovery material prevents removal.

### Startup and observation boundary

The private startup policy exhaustively classifies every CLI command and nested
variant as read-only or recovering. Adding a variant requires an explicit choice.
Artwork handoff and status observations leave pending constructor recovery alone;
recovering commands retain Core's existing recovery before shared-service dispatch.
Commands with early dispatch keep their own existing construction paths. This
classification does not grant mutation, cancellation, or launch authority.

### Local host diagnostics

CLI and Desktop share a bounded, redacted file logger initialized before
preferences, runtime leases or a library are opened. Each process uses its own
leased session namespace in the host diagnostics directory, independently of the
selected library. Preference, selection and startup failures can therefore leave
typed phase/error evidence without a healthy library. Logging is best effort:
an unavailable location, exhausted session inventory or failed writer never
changes the command result. Core's durable activity and recovery remain authoritative.

File logging defaults to application **INFO** and dependency **WARN**. CLI
stderr retains its existing thresholds: **WARN** normally, **INFO** with `-v`,
and **DEBUG** with `-vv`. New host-startup observations go only to files.
`-vv` also enables application DEBUG in that process's file log. Setting
`PORTCOVE_DIAGNOSTICS_DEBUG=1` enables application DEBUG file logging without
changing stderr verbosity. Other values have no effect. These choices are never
saved to preferences; each new process starts from its own arguments and
environment. There is no automatic timer within a running process: DEBUG ends
when that process ends. Command arguments and environment values are not logged.

JSON/JSONL stdout, human rendering, exit codes and the child's raw `exec` streams
keep their existing contracts. Explicit `-v`/`-vv` still select the pre-existing
stderr trace output around those commands. Normal exit allows up to two seconds
for the bounded file queue to flush; forced termination can lose records. A
previous session without a completed close is reported as unclean with an unknown
cause, never as proof of a crash or failed operation. Logs are redacted, not anonymous.

After a diagnostic session starts, CLI and Desktop can write a single local
event for the first Rust panic in that process. A subsequent support bundle
includes the event when the session is retained and the file is readable. The
record contains a fixed message without the panic payload, source location or
backtrace. A caught panic can produce the same event as an uncaught panic.
Hard kills, native crashes and direct aborts can bypass the Rust panic hook.

### Route-bound game-file observations

`source query PORT_ID --route managed-install --channel stable` explicitly
refreshes registered game-file observations for the selected route on the current
host. Other route choices are `external-registration`, `managed-launch` and
`external-launch`. JSON and JSONL reuse Core's route-bound snapshot; JSONL emits
the existing `verify_source` activity with a Library target and settles it after
the worker returns. This command does not register sources, plan setup, resolve
network releases or execute a game. Filtering the returned snapshot performs no
inspection. API 65 exposes the command without claiming private schema 64.
API 66 preserves this query contract and adds managed update assessments. Private
schema 64 remains unclaimed; the reference reader accepts public 65 without an
update action and requires the new update assessment only in 66.

The observation age defaults to 300 seconds and is bounded to 1–1800 seconds.
`--max-file-bytes`, `--max-hash-bytes` and `--max-elapsed-ms` may reduce the
respective 2 GiB, 32 GiB and 30-second caps; larger or zero limits are refused.
The elapsed limit is cooperative and cannot interrupt an individual filesystem
call. The same deadline also bounds projecting and publishing the routes, so a
query that runs out of time still fails and discards its result. A game-file state
does not grant setup or launch authority.

### Qualified Ghostship recovery (API 69)

API 69 adds the optional Windows Ghostship legacy recovery leaves:

```text
portcove --library <path> --json backup ghostship-legacy-plan <backup-id>
portcove --library <path> --json backup ghostship-legacy-recover <backup-id> --expected-plan <sha256> --yes
```

The selected snapshot must have Core-owned qualification from successful exact
prepared 2.0.0 consumption before the selected 3.0.0 transition. Historical
successful sessions, ordinary backup files and imported metadata do not grant
that qualification. Plan review binds source/code, the complete installation
tuple and both canonical/newer-runtime preimages. Recovery preserves both old
installations and the selected snapshot, stages a fresh 2.0.0 derivative with
only the retained persistent entries restored, and atomically selects it with
3.0.0 previous while preserving another staged installation. It creates a full
canonical safety backup with a separate newer-runtime persistent-data companion.
Ordinary restore uses only canonical `data/`; deleting that backup also deletes
the companion, which deletion preview and confirmation explicitly disclose.
The successful result returns `install`, `restored_backup`, `safety_backup` and
`runtime_safety_path`, identifying the committed derivative and both retained
backup records without a separate lookup.

An unfinished Ghostship launch or lifecycle operation holds this route. A
Preparing interruption retains private work for review. Validated Prepared
recovery rechecks phase-owned content and current policy before publication;
committed recovery only finishes forward. It never collects newer runtime data
over the selected legacy snapshot. This route is distinct from ordinary
`backup restore` and `rollback`; it does not weaken the held unqualified 3→2
transition. See the [exact contract](qualification/ghostship-legacy-data-safety-2026-10-18.md#qualified-pre-transition-snapshot-recovery).
