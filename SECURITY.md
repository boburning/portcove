# Security policy

Desktop reads its application update feed from fixed HTTPS URLs. The feed JSON
is unsigned. Before the updater installs an update, it verifies the package
signature. It also checks that the signed version matches the feed version.
The operating system applies its own trust rules. Separate TUF signatures
protect the official catalog. See [application update trust](docs/UPDATER-TRUST.md) and
[official catalog delivery](docs/SIGNED-CATALOG.md).

Portcove has no telemetry. [Privacy](docs/PRIVACY.md) explains what it sends
and [outbound requests](docs/NETWORK-REQUESTS.md) is the maintained inventory.

Report vulnerabilities through
[GitHub's private vulnerability reporting form](https://github.com/boburning/portcove/security/advisories/new).
Include the affected version, operating system, expected impact, and steps to
reproduce the problem. Include any files needed to reproduce it safely. If
GitHub cannot show the form, contact a repository maintainer privately.

Portcove treats upstream release metadata, archive paths, filenames, and adopted directories as untrusted. Important security invariants include:

- no install of acquired bytes without an accepted expected SHA-256 distributed
  through the applicable trusted source or catalog authority; the client cannot
  bless an arbitrary first download by hashing it;
- no treating upstream maintenance or archive status as acquisition authority,
  withdrawal evidence, or permission to skip exact artifact checks;
- no archive path traversal, links, special files, platform path aliases, or unbounded extraction;
- no execution during download or extraction;
- no deletion of user-data directories during version removal;
- no modification of the original directory during adoption;
- no bundled or uploaded copyrighted game source data;
- no release-signing private keys in the repository.
- no GitHub tokens in command arguments, SQLite, caches, logs, structured output, release downloads, or launched-game environments;
- bearer authorization is limited to the configured GitHub API origin, including across redirects;
- device authorization requires a public client ID and stores a token only after GitHub validates it.

The host's archived flag and Portcove's `Retired`, `Superseded` and `Abandoned`
catalog values are separate maintenance facts. Archived projects may expose
usable exact releases; those facts alone neither veto nor authorize them.
Hosted providers still revalidate GitHub or GitLab repository metadata before
returning a fresh or five-minute in-memory release selection. A `304 Not
Modified` may reuse only the last semantically valid conditional metadata body;
a temporary network failure remains a network failure and never falls back to
the release cache. Provider API redirects are rejected, so bearer authorization
cannot cross a redirect boundary. An accepted `DirectManifest` does not query a
host release API: it names one checksum-pinned artifact for every declared
platform, and normal download, archive, executable, source, install, and
rollback protections still apply. Known withdrawal, revocation and changed
accepted bytes retain their own holds. The approved #315 curated-acquisition
policy has not yet been implemented or accepted any artifact.

GitHub release SHA-256 authority has three ordered levels: a valid provider
asset digest, otherwise exact `<asset-name>.sha256` sidecars, otherwise recognized
`SHA256SUMS`, `SHA256SUMS.txt` and `checksums.txt` manifests. Lower levels are
intentionally not consulted, even when they might contradict the selected level;
an unreadable or empty exact sidecar never falls through to an aggregate. Within
the selected sidecar level, every well-formed value bound to the chosen filename
must agree, including repeated lines and duplicate sidecar assets. Equal values
are normalized to lowercase; conflicts fail with `verification` and the bounded
`checksum_ambiguity` reason, without echoing untrusted manifest contents.

Sidecar names are matched without ASCII case sensitivity. Manifest filenames
remain case-sensitive after the existing leading `*` and `./` normalization.
Only exact sidecars may supply a bare digest. Unrelated names and malformed hash
lines supply no authority. Selection permits at most eight sidecar assets before
any download (`checksum_source_limit` on excess), downloads sequentially with a
30-second timeout per response, and retains the existing credential-free client
and five-redirect ceiling. Each body is limited to 1 MiB, bounding total body
processing to 8 MiB; network, encoding and size failures never return a partially
collected digest. None of these values are derived from the downloaded payload.

Every production child process is created through the core-owned typed child-process policy. It starts from a reviewed operating-system/session allowlist, removes GitHub credentials plus credential-shaped token, secret, password, API-key, cloud-key, SSH-agent, and askpass variables, and then adds only the operation's checked Portcove/upstream variables. Native executables may receive literal caller arguments. Windows batch launchers receive only fixed, metacharacter-checked catalog arguments and reject caller-supplied arguments before process creation.

Launch supervision is parent-independent in the desktop. A detached native helper holds the per-port lock, persists the supervisor/child/exact-install identity, waits for game exit, and collects saves before clearing the session. The Tauri process only observes this state. A crashed helper leaves a fail-closed row that startup recovery resolves against the recorded process and install; it is never reinterpreted as a successful launch. CLI interrupts are forwarded to the child's process group while Portcove remains alive to collect saves.

Install and adoption payloads are built and verified privately before same-volume publication. Removal quarantines only paths already registered inside the managed versions tree before deleting metadata. Startup recovery advances only durable, unambiguous operation states; untracked final directories are reported for review and are never automatically deleted.

Cancellation is cooperative and core-owned. A durable request races atomically with closing the preparation phase; prepared or published operations continue through their existing recovery protocol. Activity locks protect live workers from another process's orphan recovery. Cancellation never kills a blocking mutation worker or interrupts restore, migration, library transfer, or supervised save collection, and a cancelled outcome is reported only after it is recorded in the activity ledger.

Release and private-toolchain archives share one preflight policy. Downloads enforce declared and global compressed-size bounds while streaming. Extraction writes nothing until entry types, normalized collision keys, path aliases, resource quotas, compression ratio, and destination free space pass. On Unix, extraction preserves only whether a regular file was intended to be executable, normalizing executable files and directories to `0755` and data files to `0644`; ownership and setuid, setgid, and sticky bits are never restored from an archive. Archive paths are deliberately ASCII-only until Portcove has a proven cross-platform Unicode normalization contract.

Bundled game runtimes follow that same policy and belong to an immutable game version, outside persistent user data. The manifest binds their artifact and origin; explicitly adopted trees never claim vendor archive provenance. Every immutable game/runtime file is checked before launching a runtime-bearing install, including Java archives and extensionless module data. Missing legacy runtime identity blocks launch before an upstream bootstrap downloader can run.

Display tags are not trust identities. Every new or re-adopted install has a content-addressed artifact identity, a byte-bound manifest identity, and one persisted catalog-selected executable. Exact relative executable hints select one reviewed path; legacy basename hints fail on multiple case-insensitive matches. Active, staged, retained, rollback, recovery, and launch paths rehash the immutable critical set before changing a pointer or creating a process. Launch alone also rejects newly introduced loader-read configuration beside the executable; every path rejects new programs, libraries and symlinks there. Loader-read configuration is a reviewed, Core-owned list (`install::is_loader_sensitive_name`) of names that proxy-DLL loaders, ReShade, DXVK, ENBSeries, Godot, CPython, .NET and the Windows loader read (for example `dinput8.ini`, `xaudio2_9.ini`, `ReShade.ini`, `dxvk.conf`, `override.cfg`, `pyvenv.cfg`, `*._pth`, `*.exe.config`, `*.runtimeconfig.dev.json`, `*.exe.manifest` and `*.exe.local`), undeclared portable markers (`portable.txt`, `<engine>_portable.ini`), and `debug.ini`, which opens a developer listener in reviewed NES/SNES-recomp runtimes, matched case-insensitively. This keeps the intent of audit finding PCV-REAUD-003 (#237, #17, #20); on November 14, 2026 the owner narrowed it from every new `.ini`, `.cfg` or `.toml` to that list (#5359). In full-integrity runtimes, every undeclared file is classified. An undeclared file is a hazard when it is a link, reparse point or other non-regular entry; when its name is a program or script (`exe`, `appimage`, `bat`, `cmd`, `ps1`, `sh`, `msi`, `jar`, `vbs`, `lnk`) or code (`dll`, `so`, `so.N`, `dylib`, `asi`, `node`, `ocx`, `cpl`, `sys`, `drv`, `com`, `scr`, `js`, `mjs`, `cjs`, `py`, `pyc`, `pyo`, `pyd`, `pth`, `lua`, `luac`, `psm1`, `wsf`, `hta`, `jse`, `vbe`, `gd`, `gdc`, `pck`, `wasm`, `class`); when it has an executable mode bit; when its first four bytes are an executable signature (PE `MZ`, ELF, Mach-O, universal binary or Java class, or a `#!` interpreter line); or when it is anywhere under the `resources` folder beside the executable of an Electron-shaped package (one that ships `resources/app.asar`, `default_app.asar` or `electron.asar`). Changed, missing or permission-changed package files are hazards too. A hazard anywhere holds launch, update, rollback, removal and backup. Every other undeclared regular file is an unknown player-side file: it is reported and backed up separately, and it does not hold those operations. Saves, exact generated metadata, and catalog-declared mutable configuration are excluded from that launch-time set. Legacy rows without these identities remain visible but fail closed until replaced or re-adopted.

Library import accepts an explicitly reviewed, trusted local backup into a new or empty library. Metadata, content inventories, paths, selected executables, and current persistence/critical-file contracts are verified before the restored library becomes openable. Backup metadata is not an independent publisher signature: only import backups whose origin you trust. Imports never open or migrate the input database, upload source files, merge into existing installed state, or copy credentials. Incomplete transfers remain gated and recoverable; old input and ambiguous copied data are retained.

Report a problem or send feedback builds a GitHub bug report or feedback issue from facts Core already holds: the Portcove version, platform, the game ID and installed version, its last launch outcome and exit code, and a short count-only summary of the library checks. Core replaces the values it recognizes: credentials matched by the shared diagnostic redactor, the library folder, the home folder, the account folder name in any user-profile path, the server and share of a Windows network path, and the configured user name when it has at least three characters. It applies the same redaction again to the player's final text, so an edit cannot add one of those recognized values. This is not anonymization: other absolute paths, file names, game and mod names and anything the player types remain as written, and the dialog says so. The player sees the complete text before anything is sent, and nothing is sent until they choose how. Preparing, editing, cancelling and copying stay on the device; opening the prefilled form puts the reviewed text in the link's query, which the browser sends to GitHub when it opens the page. A link is opened only for the fixed project bug-report or feedback form with a fixed set of fields; a report too long for a link, or one the player chooses to copy, goes to the clipboard instead. A player signed in to GitHub may instead choose Submit: Core then creates the issue on `boburning/portcove` under that player's account, using the same redacted text and form headings, with the GitHub sign-in or token Portcove already holds for release checks; Portcove's own GitHub App sign-in has issue access on that repository alone, and the dialog names the account before Submit. Portcove has no endpoint of its own, the sign-in token never reaches the Desktop webview, and saves, game files, logs and support bundles are never attached.

Signed catalog delivery uses explicit Ed25519 public-key pins, strict signature verification, bounded payloads, expiration, and a monotonic replay floor. Unknown or revoked keys, tampered/expired/future-dated envelopes, old sequences, invalid catalogs, and changes to embedded source/execution/persistent-data contracts are rejected. A trusted publisher can change release resolution URLs and metadata; verify its public key independently before granting trust. Release SHA-256 verification remains mandatory. Private signing keys never enter the application or support bundles. Startup stays offline-capable through a verified cache and embedded fallback. These guarantees assume an intact local database and a reasonably accurate system clock; restoring an older complete database also restores its replay history. Explicit metadata import does not transfer trust configuration. See [the delivery contract](docs/SIGNED-CATALOG.md).
