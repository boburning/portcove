# Development tools

Use the [Frontend workflow](#frontend-workflow) to install the pinned tools
and run focused checks. When you pick up work, use the
[Warm single-session workflow](#warm-single-session-workflow). Before you run
large jobs, read [Shared local resources](#shared-local-resources).
[Quality](QUALITY.md#required-hosted-baseline) lists the tests and reviews
required to merge.

## Dependency patches

- **Tauri event registration.** The patch applies to `@tauri-apps/api@>=2.12.4 <3`
  and releases the callback allocated by a rejected `listen()` and rethrows the
  original error. The workspace pins 2.12.4. Both published entrypoints at
  2.12.4 and 2.12.5 retain the refused handler; `event.js` and `event.cjs` are
  identical in both, and upstream `packages/api/src/event.ts` is unchanged
  between those tags. A changed patch context or out-of-range version fails
  installation.
  `desktop-events.test.ts` uses the actual API with an emulated transport and
  checks successful registration and unlisten alongside a refused registration.
  It fails against an unpatched install.
  Remove the patch when the selected upstream ESM and CommonJS entrypoints
  pass the cleanup and live-listener controls. The existing native
  rejected-registration and late-disposal scenarios exercise the WebView lifetime.
  [Published API 2.12.4](https://www.npmjs.com/package/@tauri-apps/api/v/2.12.4),
  [published API 2.12.5](https://www.npmjs.com/package/@tauri-apps/api/v/2.12.5)
- **Localization lint.** i18next-cli 1.95.3 uses upstream namespace-aware
  interpolation lint instead of the former local default-namespace patch.
  Keep the missing and provided nested interpolation controls and the
  translated-placeholder checks in `check-i18n-negative-fixture.mts`.
  The same check verifies that the CLI and its glob dependency use the same
  bounded minimatch implementation.
  [Upstream namespace fix](https://github.com/i18next/i18next-cli/blob/v1.95.3/CHANGELOG.md#1913)
- **Signing transport.** The `@sigstore/sign@5.1.0` patch routes signing
  requests through the explicitly scoped Portcove transport. Published 5.1.0
  owns its HTTP client and retry loop. The existing signing tests exercise scope
  isolation, refusal outside a scope, bounded response handling and ordered
  signing calls. Remove the patch when a supported SDK hook can carry that
  transport for all signing requests while preserving refusal of ambient HTTP
  and retry fallback. The regressions are in
  `release-coordinator-checkpoint-signing.test.mts`.
  [Published signing SDK 5.1.0](https://www.npmjs.com/package/@sigstore/sign/v/5.1.0)
- **GTK dialog formatting.** Desktop's `tauri-plugin-dialog@2.8.4` requires RFD
  `^0.17`. The vendored RFD 0.17.2 backports the literal GTK secondary-text
  format fix published in RFD 0.18.0. The provenance contract checks the
  publisher's files and the targeted change. The package rehearsal exercises
  the actual GTK constructor. Check compatibility through the existing
  dependency review when a fixed RFD 0.17 release appears or a supported dialog
  release admits a fixed RFD version. Remove the vendor tree, source patch and
  qualification inputs together after that graph passes the GTK and native
  open/save/cancel/overwrite checks. [RFD release](https://github.com/PolyMeilex/rfd/releases/tag/0.18.0)
  · [Backport qualification](https://github.com/boburning/portcove/pull/3948)
  · [Dependency workflow](https://github.com/boburning/portcove/issues/1372)

The workspace signing SDK dependency tree resolves make-fetch-happen 16.0.2 and
cacache 21.0.2, whose published dependencies select glob 14 directly. The workspace
localization CLI also consumes glob 14 and minimatch 11. The development glob
regression exercises both installed consumers. The separate Renovate tooling
client still declares glob 13.0.6 and minimatch 10.2.6. Verify the applicable
overrides in each separately generated tooling-client graph.

Root pnpm `patches/*.patch` changes, including removal, select the complete UI
suite. Their bytes also invalidate format, UI and release evidence fingerprints.
Unrelated files in that directory remain subject to unknown-input refusal.

## Verification input and execution identities

`native-rejected-listener-registration` is a standalone Windows qualification
scenario. While actual Core preparation is running, it changes one owned event
registration argument to an invalid name containing a space. Tauri itself rejects
the request; its response is returned unchanged. The harness checks that the
rejected handler and invoke callbacks settle, degraded live-update guidance and
read-only refresh remain usable, and a genuine library-generation remount obtains
a fresh listener without repeating preparation. This controlled invalid-input
case does not establish natural transport loss or Linux listener qualification.

The Windows/Linux native CLI wrapper captures declared inputs before importing
the harness. Supported standalone products and cached drivers execute retained
bytes; path-sensitive or unestablished layouts retain the original path with
cooperative content checks. Helpers are checked before the target import,
application/driver launch boundaries and after execution. Already loaded trusted
verifier inputs remain separately labeled observations. These mechanisms do not
prove immutable consumption of every live-path dependency.

Version-3 native receipts keep original and retained identities, consumed paths,
binding mechanisms and limits. Version-2 receipts remain readable historical
observations; retention established later is a new observation, never backdated
custody. Input capture shares the selected existing execution deadline and awaits
its worker before reporting cancellation. Publication admitted before late
cancellation is preserved; required execution/acceptance is never inferred from
the retained object.

Build-input fingerprints, product-artifact identities, harness identities and
execution/qualification bindings are separate comparison fields. Runtime,
fixtures, initial state, selected requirements/scenarios and criteria affect
execution reuse even when product bytes match. Source-head provenance is separate
from content reuse; documentation-only changes need not rebuild the frontend.
Existing exact-head CI remains required.

Vite Task executes or restores the frontend bundle from its tracked inputs and
declared output scope. Native verification observes the resulting bytes.
Native compiler/version observations do not seal SDK/system-provider inputs;
native product build skipping remains unavailable at that boundary. Normal
Cargo invocation and supported incremental behavior remain. This extends only
the existing Windows/Linux profiles, not a universal cache or dependency engine.
See [the comparison decision](adr/0002-separate-build-reuse-from-qualification.md)
and [delivery terminology](../GLOSSARY.md). Packet stages described in that ADR
are the chosen boundary for the later package component, not a new global gate.

Supported finite heavy commands acquire local resources at execution, including
Rust tests/builds, full Vite+ checks, UI suites, advisory Fallow runs and the
Windows Docker adapters. Use those entrypoints concurrently; do not bypass their
guards or terminate another owner's work. `just resource-status` only observes
running/queued records and coverage gaps. Missing records never prove machine idle.
See [shared local resources](#shared-local-resources).

Use `node scripts/checked-git.mts -- <git arguments>` for a checked call, or
`node scripts/checked-git.mts --sequence <owned-json-file>` for dependent calls.
The JSON is an ordered array of argument arrays, for example
`[["rev-parse", "--verify", "HEAD^{tree}"], ["diff", "--check"]]`.
Git receives literal arguments and the first failed exit, timeout or spawn stops
the sequence. Resolve source/target/tree identities before mutation; conflicts
stay visible for explicit resolution. Other PowerShell callers still check each
native exit immediately.

Retain raw JSON, then use `node scripts/report-summary.mts KIND FILE`
to inspect decision-relevant fields within 16 KiB, with omission counts and raw
evidence references. `--help`/usage lists supported report kinds. The `native`
kind shows recorded runner/executable identities, outcomes, selected
checks and gaps. It omits custody trees and does not infer compiled-source,
installed-package or human acceptance from the receipt.
CI summaries accept REST and `gh` job IDs and never claim complete pagination. Delivery watch
retains its existing observations under ignored `work/pr-delivery`; inspect those
snapshots instead of issuing duplicate status queries. Fetch logs for the identified
failed job rather than an entire multi-job workflow. Fallow retains
original analyzer bytes, stderr and source/scope/version metadata below
`work/fallow-reports`; inspect these before requesting another scan. Selected static gates run
before compilation and tests; complete selected and hosted obligations remain.

## Focused validation and bounded delivery reads

Maintainer entrypoints expose task-specific `--help` with their purpose, required
arguments, options and examples. This includes `check-fallow-report.mts`,
`repository-settings.mts`, `quality-tools.mts`, `roadmap.mts`, `sign-catalog.mts`,
`check-release-metadata.mts`, `check-retcomm-upstreams.mts`,
`qualification-report.mts` and `dev-storage.mts` under `scripts/`. Top-level help exits
without reading task inputs, contacting GitHub, installing tools, changing
repository settings or cleaning storage. Roadmap field-specific help reads only
the checked-in configuration to list canonical field values. The packaging, installer-test, release
preflight and quality-bootstrap PowerShell entrypoints also accept `-Help`.
Help describes the command; it does not establish qualification or authorize
signing, publication or destructive operations.

Use `just test-ui FILES` for literal test files. It validates every path before
execution and reconciles requested files with Vitest's executed report. A successful
partial match or an unexpectedly wholly skipped file is a failure. Individual
skipped tests are reported separately. The disabled intentional browser-failure
probe has one explicit file-level skip reason; enabling the probe removes that
permission, and a selection with no runnable tests always fails. Use
`just test-ui-related FILES` for source files and import-graph coverage instead.
Both routes retain the existing isolation, timing and resource contracts.
Use the literal-file wrapper rather than direct Vitest filename filters, which
can silently accept a partial match.

Read `node scripts/roadmap.mts set --help` for current field flags and values;
command-specific help runs offline without acquiring a live-operation lock.
Use `--summary` on Roadmap context/doctor and Renovate inspection for a retained,
16 KiB projection; it is mutually exclusive with full `--json`. The report-summary
route also supports `renovate` and `ui` reports. Raw evidence is retained before
summary success, and missing retention fails explicitly.

For a bulk intake blocked by GraphQL quota, callers can import
`RestPortIntakeClient` from `scripts/roadmap-rest-intake.mts`. It uses the same
canonical `createPortIssue` renderer and duplicate checks, with a complete
open/closed REST repository traversal and exact REST Project item/field readback.
Authenticated conditional page requests require a fresh `304`; cached pages never
establish offline coverage. The existing credentials and provider backoff remain
in force. Capture the issue identity through `onIssueCreated` before the separately
fallible Project operation, as with the ordinary client.
The repository scan brackets creation identities and the most recently updated
issue. Pull-request edits do not invalidate issue coverage; newly created records
and changed issues still invalidate the read. The update marker follows validated
pages past pull requests, and must agree with the complete collected issue body.

This route initializes only issues created by that client instance. REST Project
lists are active-only in the verified provider contract; they cannot establish
archived membership, historical normalization or global Roadmap health. An
ambiguous add is retained for explicit recovery, never blindly repeated. Preserve
normal scoped/full-batch doctor requirements and use the archived-inclusive route
for the final reconciliation. Fresh preimages and exact readbacks detect observed
planning conflicts; the REST field update does not provide an atomic compare-and-swap.

Use `node scripts/pr-delivery.mts inspect --pr N --head SHA --summary` for a bounded
current delivery observation. Optional hashed review/acceptance/watcher references
are described in [contribution conventions](CONTRIBUTION-CONVENTIONS.md#review-and-merge).
Missing or stale references stay unknown; the inspector performs no remote writes
and establishes no new gate or approval authority.
A current watcher reference lets inspection resolve checks against the same
complete job lineage as the watcher. While a selective retry is active, an
older failed check can wait for its replacement within the existing deadline.
Current-attempt failures and failures on a terminal run remain actionable.

Use one `just pr-watch` per source/run/attempt/deadline binding. Opt into
`--progress` for change-only workflow/check observations on stderr while final
JSON stays on stdout. Repeated unchanged observations remain quiet. Consume the
progress stream live; redirect only stdout when retaining the final JSON result.
Use `node scripts/report-summary.mts watch FILE` for its bounded final summary.
Consume the watch result or retained snapshots; retrieve the identified failed
job when needed.

For agent delivery, hand off the wait to the local worker when available. End
the turn once the worker acknowledges the saved watch. For a foreground run,
consume the final report or retained evidence. A collector timeout calls for
inspection of the bound run before deciding whether execution needs repeating.

### Local Codex PR handoff

Run the watcher on the Linux runner under the account that owns the Codex daemon
and the authenticated GitHub CLI. A systemd user service keeps the worker alive
after logout and recovers its SQLite journal at boot. Use a stable, reviewed
Portcove tools checkout for the service. Install the checkout's pinned Node and
dependencies, `just`, `gh`, and a Codex build whose `queue --help` includes
`--resume`. The worker uses Python 3.11+ and its `websockets` package for local
daemon readback. Run these once on that host, with those tools on PATH.

```sh
cd /absolute/path/to/portcove-tools
gh auth status
codex app-server daemon start
codex app-server daemon version
codex queue --help
python3 -m venv work/pr-wake-venv
work/pr-wake-venv/bin/pip install websockets==16.0
install -d -m 700 "$HOME/.local/state/portcove/pr-wake" "$HOME/.config/systemd/user"
tools_checkout=$(pwd -P)
codex_cli=$(command -v codex)
cat > "$HOME/.config/systemd/user/portcove-codex-start.service" <<EOF
[Unit]
Description=Start the existing local Codex daemon

[Service]
Type=oneshot
RemainAfterExit=yes
Environment="PATH=$PATH"
ExecStart="$codex_cli" app-server daemon start
EOF
cat > "$HOME/.config/systemd/user/portcove-pr-wake.service" <<EOF
[Unit]
Description=Portcove local pull request watcher
Wants=portcove-codex-start.service
After=portcove-codex-start.service

[Service]
Environment="PATH=$PATH"
Environment="PORTCOVE_PR_WAKE_STATE=%h/.local/state/portcove/pr-wake"
ExecStart="$tools_checkout/work/pr-wake-venv/bin/python" "$tools_checkout/scripts/pr_wake.py" serve
UMask=0077
Restart=on-failure
RestartSec=15

[Install]
WantedBy=default.target
EOF
loginctl enable-linger "$(id -un)"
systemctl --user daemon-reload
systemctl --user enable --now portcove-pr-wake.service
systemctl --user status portcove-pr-wake.service
```

Use the same `CODEX_HOME` and GitHub CLI configuration in the service and owning
session. If either uses a custom location, set it explicitly in the service
environment for each relevant unit. The units use the existing logged-in
accounts. If the runner already starts its Codex daemon at boot, point
`Wants` and `After` at that service instead of installing the oneshot unit.
The watcher can restart independently of the shared daemon. Confirm that
the shell PATH written into the units contains persistent tool directories.

Start the owning Codex thread on that local daemon in the PR worktree, with
write access to the journal directory. For the Codex CLI with workspace-write
sandboxing, run `codex --add-dir "$HOME/.local/state/portcove/pr-wake"` in
that worktree. Supply the actual run and attempt. A queued workflow may have
a run and attempt before any job starts. Supply a finite UTC observation
deadline at handoff, and retain it across restarts. The journal records GitHub's
run creation and first observed attempt-job start separately. The timeout
configured on GitHub still governs job execution.

```sh
export PORTCOVE_PR_WAKE_STATE="$HOME/.local/state/portcove/pr-wake"
tools_checkout=/absolute/path/to/portcove-tools
python3 "$tools_checkout/scripts/pr_wake.py" handoff --pr NUMBER --head SHA --run RUN --attempt ATTEMPT --deadline UTC
```

The command reads the thread UUID injected by Codex and checks the local
worktree HEAD. The service reads that exact thread and its queue and turn history,
verifies its worktree, and commits the acceptance timestamp to the journal.
Wait for the receipt with `accepted` before ending the model turn. An
unacknowledged handoff can be retried with the same binding. After the required
review of a new head, the same owner can hand off its new binding while the
repair turn is active. The worker reconciles the previous event before
accepting the replacement.

The worker runs `just pr-watch --sample --json` locally. Ordinary polling
starts no Codex turns. The worker also listens
for PR events when supported by the account and `gh`. Each attachment and
reconnection triggers a fresh read because GitHub does not replay missed events.
A check-suite event triggers the full required-check evaluation. The three-minute
poll also catches conversation comments that address the PR author from a
repository owner, member, or collaborator, and submitted review feedback on the
bound head. Duplicate hints coalesce before evaluation. The GitHub CLI's
preview subscriptions expire automatically.

Each actionable event is written to disk before the worker invokes
`codex queue --thread UUID --resume --message EVENT`. The worker reads the
target thread's persisted user message and turn ID as pickup evidence. After
an outage it checks the target's queue and history and resumes an existing
queued message if it finds one. The message asks the owner to claim the event
once and re-read the live PR before proceeding. A completed, claimed turn
settles the event. The worker retries once after a failed or interrupted turn,
or after a turn ends without claiming the event. The recovery turn reads prior
work and current PR state before repeating any action. If `status` reports a
`delivery_error`, open the saved UUID, inspect its last turn and current PR,
and resolve the retained action in that thread. `receipt EVENT` shows both
turn IDs. Raw check evidence stays local.
To read its bounded summary, redirect the event's `report EVENT` output to
a file, then run `node scripts/report-summary.mts watch FILE`.

Use these commands under the same account to inspect or recover delivery.

```sh
python3 "$tools_checkout/scripts/pr_wake.py" status NUMBER
python3 "$tools_checkout/scripts/pr_wake.py" receipt EVENT
python3 "$tools_checkout/scripts/pr_wake.py" pause NUMBER
python3 "$tools_checkout/scripts/pr_wake.py" resume NUMBER
python3 "$tools_checkout/scripts/pr_wake.py" cancel NUMBER
codex app-server daemon start
systemctl --user restart portcove-pr-wake.service
journalctl --user -u portcove-pr-wake.service -n 50
```

Pausing stops new sends and removes an outstanding queued copy when reachable.
Use `resume` to re-enable the watch. Cancellation, merge, and closure retire
the watch after queued copies are reconciled. The event journal retains delivery
receipts. A pause or cancellation after a turn has started prevents new claims.
Use the thread's normal interrupt control to stop work already claimed.

Use a disposable local Codex thread to validate host activation. Register a
disposable PR with pending checks, end the turn and close the Codex window.
After an actionable condition, use `status NUMBER` to get the event ID and
`receipt EVENT` to verify the picked-up turn and registered UUID against the
daemon's thread history. The
fixture command `python3 scripts/pr_wake_test.py` covers controlled-clock
polling and recovery independently of host activation.

### Connector delivery observations

Identify the supported delivery capabilities at pickup. An unavailable or
unauthenticated local `gh` does not establish that the connected GitHub surface
is unavailable. Inspect the actual connector tools for source publication and
lease-guarded branch updates, PR writes, complete REST check/job/commit reads,
decoded failed-job logs, an expected-head squash merge, and postmerge readback.
Use an available supported route under existing authorization. Report a missing
operation precisely; tool names alone do not prove permission to execute it.

The connector's REST surface may omit closing-issue relationships or Project
fields. Use complete GraphQL coverage when available. Without GraphQL, the
closing inventory can be reconstructed over REST. Its relationships are the
closing keywords in the PR body; a keyword followed by any other reference-like
text (markup, `GH-` shorthand, another URL form, a zero-padded number) refuses.
The complete PR issue timeline
(`GET /repos/{owner}/{repo}/issues/{n}/timeline?per_page=100&page=N`) must
contain the head's `committed` event and no `connected` or `disconnected`
event, because REST does not identify a manual Development link's counterpart.
Completeness needs both the page sizes and the `Link` header: every page but the
last is full and links the next, and the last is short and links none. Any such event, an unbound or partial timeline, or a PR
change between the bracketing reads leaves the inventory unknown; use GraphQL or
a direct GitHub UI observation paired with bracketing raw PR reads instead. The
live merge helper falls back to this reconstruction only when GraphQL answers
HTTP 403, including an exhausted rate limit; integrity failures and other
errors never fall back. GitHub documents `connected` on pull request timelines,
but not for a link from an issue in a repository the reader cannot see, so the
reconstruction also requires the latest `closing-inventory` check run on the
exact head (`GET /repos/{owner}/{repo}/commits/{head}/check-runs?check_name=closing-inventory&filter=all&per_page=100`)
to have succeeded, from the GitHub Actions app, in a completed
`pull_request_target` run of `.github/workflows/closing-inventory.yml` whose
`pull_requests` lists exactly this pull request
(`GET /repos/{owner}/{repo}/actions/runs?check_suite_id={suite}&per_page=1`);
fork pull requests list none and refuse. After a merge GitHub empties that
list, so the merge readback accepts an empty list only for the exact suite
verified immediately before the merge;
see the [closure contract](CONTRIBUTION-CONVENTIONS.md#review-and-merge). Issue bodies and REST issue reads cannot
establish live Project fields. An unavailable or partial inventory remains
unknown, with the exact missing observation recorded; do not silently
substitute an empty array.

GitHub may link later REST pages through `/repositories/{id}/…` instead of
`/repos/{owner}/{repo}/…`, for example check runs with `filter=all` beyond one
100-result page. The delivery helper follows such a `Link` only after binding
`{id}` from an authenticated `GET /repos/{owner}/{repo}` whose `full_name` is
this repository, never from the `Link` itself. It then requests the same page,
query unchanged, through `/repos/{owner}/{repo}/…`, because some proxies refuse
numeric-id repository paths. A different id is refused as outside the admitted
scope. The closing-inventory timeline reads take only the
page number from `Link`, so they keep requesting the `/repos/` route.

The existing delivery command has two offline operations for connector callers:

```text
node scripts/pr-delivery.mts prepare-merge --pr NUMBER --head SOURCE --target TARGET --tree COMPOSED_TREE --run RUN --attempt ATTEMPT --snapshot-file /absolute/prepare.json --closure-intent-file /absolute/intent.json --merge-message-file /absolute/message.json --json
node scripts/pr-delivery.mts verify-merge --pr NUMBER --head SOURCE --target TARGET --tree COMPOSED_TREE --snapshot-file /absolute/readback.json --closure-intent-file /absolute/intent.json --merge-message-file /absolute/message.json --json
```

Supply the independently reviewed source, current target, composed tree and
identified authoritative workflow run/attempt. The intent/message files use the
existing formats in [contribution conventions](CONTRIBUTION-CONVENTIONS.md#review-and-merge).
Every input is an absolute regular-file path with bounded UTF-8 JSON reads.
Snapshot validation shares required-check selection, authoritative job binding,
candidate-message/closure validation and actual squash-message readback with
the CLI path. It creates no remote write, approval or new local requirement.

GitHub's [test-merge generation policy](https://github.blog/changelog/2026-02-19-changes-to-test-merge-commit-generation-for-pull-requests/)
can retain an older preview after only the target tip advances. Refreshing the PR
page does not regenerate it. Do not push an otherwise unnecessary integration
commit merely to refresh that preview. When it is historical, run preparation
from the reviewed source checkout with `--verify-local-composition`. Fetch the
exact source, current target and observed preview objects before collecting the
snapshot; the verifier performs no network access.

This option checks the actual stored commit bytes and ordered preview parents,
requires the preview target to be an ancestor of the current target, and computes
both preview and current merge trees in an isolated temporary object-only Git
repository. The current result must equal the independently reviewed `--tree`.
It brackets the checkout head and retains the original sixty-second collection
budget, including the computation. Missing history, conflicts, mismatched trees
and expired observations refuse preparation. Repository/global Git configuration,
replacement refs, hooks, external merge drivers and lazy fetching are excluded;
the source checkout is unchanged. Bounded command failures retain their output
through the existing delivery evidence mechanism. Without this option, the
provider preview must still match the current target and reviewed tree exactly.

The snapshot envelope is `format_version: 1`, `repository: "boburning/portcove"`,
`phase: "prepare-merge"` or `"merge-readback"`, and
`collection: { started_at, completed_at }` with absolute UTC times. Collect the
raw observations in one existing sixty-second window; validation also refuses
evidence older than that window. Retain complete provider payloads rather than
inventing success summaries.

| Field                             | Required observation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pull_before`, `pull_after`       | Raw PR reads bracketing collection, with stable source, target ref, state, preview, title, body and commit count.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `target_before`, `target_after`   | Raw target-branch reads. Preparation matches the independently expected target; readback matches the actual merged commit. The PR's historical `base.sha` is not the live branch tip.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `closing_before`, `closing_after` | Each supplies `observed_at`, `method` (`graphql`, `direct-ui-with-bracketing-rest` or `rest-timeline`), `complete: true`, `number`, `head`, `title`, `body`, `total_count`, and unique `owner/repository#number` relationships. Both must match the raw PR and each other. `rest-timeline` also supplies `timeline_pages`: one `{ url, link, events }` per page, holding the exact `per_page=100&page=N` request URL, the raw `Link` header (or `null`) and the raw events. The helper derives the relationships from them and the body and refuses any difference. It also supplies `inventory_checks` and `inventory_runs`, the raw responses of the two `closing-inventory` reads above. |
| `run_before`, `run_after`         | Preparation only: raw terminal workflow reads matching source, run, attempt and repository throughout collection.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `preview`                         | Preparation only: raw provider Git commit object. Normally its parents/tree must match the current target/source and reviewed composition. A historical target is accepted only with actual local composition verification. This does not establish the actual CI checkout.                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `checks`, `statuses`, `jobs`      | Preparation only: complete unique-ID inventories with provider `total_count` and `check_runs`, `statuses`, or `jobs`; combined status also retains its `sha`. Collect every page and use the all-attempt job inventory for legitimate selective retry lineage.                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `commits`                         | Preparation only: complete ordered candidate commit objects, preserving each full message and ending at the expected source.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `prepared`, `actual_commit`       | Readback only: the retained preparation output and the raw merged Git commit object. Parent, tree, message, PR and closing inventory must match the independently supplied expectations.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |

Confirm actual independent review, owning acceptance, current repository rules,
the authoritative CI workflow/path/event, and the tested CI checkout separately.
Compare its actual commit parents/tree with the reviewed composition; reconcile
relevant target advances without claiming an untested target was tested. Preparation
records the provider preview target/tree separately from the current composition.
The helper validates supplied observations;
it cannot authenticate their origin or turn a declaration into those authorities.
After successful preparation, invoke the authorized connector merge promptly
using the exact returned `merge_request`, including `expected_head_sha` and the
checked squash message. Source/target/body drift requires fresh reconciliation.
There is no provider atomic precondition for closing relationships or target tip.

After any merge response, including an error, collect fresh readback before
considering another mutation. GitHub clears a workflow run's `pull_requests` once
the pull request merges, so preparation records the `closing-inventory` check
suite it validated (`closing_inventory_suite`). A merged readback accepts that
run's empty `pull_requests` only for that exact suite; any other run, a
preparation without it (including GraphQL or direct-UI preparations, which
record none, so their readback also uses GraphQL), or an unmerged pull request
still refuses. `verify-merge` requires the actual single-parent
squash, expected tree/message, merged PR, target branch and unchanged closing
inventory. A failed or unavailable readback remains an unknown outcome: inspect
the remote state and reconcile it without automatic retry or local cleanup.
Reuse the existing issue/PR evidence and inspector/watcher references for
continuation; these snapshot files are retained observations, not a second queue
or approval ledger.

Installed frontend operations resolve the package-declared local Vite+ executable.
The build child filters `TAURI_SIGNING_*`; native signing retains its own inputs.
Provision the declared Node/pnpm and frozen dependencies first. Corepack is an
optional provisioning choice and is not an installed operation prerequisite.

For a dependency-only bundle comparison, use:

`node scripts/frontend-build-compare.mts --baseline ROOT --candidate ROOT --dependency NAME --evidence-root ROOT`

Both inputs must be clean, distinct, nonnested Git checkout roots with equivalent
tracked source/configuration except the declared dependency and its narrow lock
transition. Archives, dirty/ignored source contamination and existing build
outputs are refused. Run install and build in both using the same pinned manager.
The external evidence root retains a unique attempt, heads, input hashes, versions,
command streams and asset inventories. JS and CSS raw/gzip totals stay separate.
Failures and build outputs are preserved; the command never cleans caller roots.

GitHub Actions SHA pins use their exact full release tag in the trailing version
comment when that tag binds the same commit. Renovate extracts the comment as the
current version while GitHub executes the immutable SHA. Keep both representations
consistent: a floating major comment can select a digest-only update whose
release timestamp is lost by affected Renovate versions
([upstream #45236](https://github.com/renovatebot/renovate/issues/45236)). Full release
versions use normal version-update timestamps; the one-day, timestamp-required
policy and coordinated review still apply. A retargeted tag or missing timestamp
remains held rather than receiving a manual passing status.

For the retained serde_json engine investigation, use:

`node scripts/renovate-engine-probe.mts --engine ENGINE --workspace INPUT --config renovate.json --observed-at ISO_TIME --evidence-root ROOT`

Supply a complete isolated Cargo input with its pre-update lock and the official
engine matched to `scripts/fixtures/serde-json-renovate-44.156.3.json`. The probe
copies inputs to a unique evidence attempt and checks source hashes, extraction,
preset/lookup Result shapes, effective policy and pending flags before Cargo.
It needs an eligible selected release plus a newer ineligible compatible release
at the explicit clock. Historical clock replay is local evidence, not hosted
uptake. Real registry/artifact observations and synthetic policy boundaries are
labelled separately. Engine/source drift requires fresh capture and adapter
review; missing command records fail. #1973 still needs a naturally occurring
hosted proposal/artifact readback, and full lockfile maintenance remains outside
this scoped transitive-age guarantee.

Playnite build-package updates use the existing
[manual reviewed MSBuild route](../integrations/playnite/README.md#build-package-maintenance).
The [NuGet compatibility investigation](qualification/playnite-nuget-renovate-2026-10-21.md)
records why the classic project/lock pairs remain outside NuGet-manager coverage
and the evidence required before adopting it. PSScriptAnalyzer's custom NuGet
datasource remains independently configured in `renovate.json`.

## Roadmap checks

Roadmap maintenance is separate from local toolchain readiness. Use
`node scripts/roadmap.mts doctor --issue N --json` for routine affected-record
checks. Commands retain failure diagnostics and recovery conditions automatically.
Full Roadmap doctor is for substantial planning changes and release readiness;
the event-driven hosted workflow has no periodic schedule. See
[scoped checks and full audits](PROJECT-GOVERNANCE.md#scoped-checks-and-full-audits).

## Frontend workflow

The existing setup-vp steps enable its exact toolchain cache using
`pnpm-workspace.yaml` and `.node-version` as the version authorities. The versioned
CLI/runtime and selected managed package manager caches are separate from the
project dependency cache; configuration, credentials and package stores are not
archived. Missing or invalid restores fall back to normal installation. Existing
cache-save controls apply to both. Inspect setup and post-action time together
before claiming a speedup; a cache-hit output alone is not a latency measurement.

### TypeScript execution and compatibility files

Maintained first-party code defaults to TypeScript: `.ts`/`.tsx` for bundler
inputs, `.mts` for directly executed ESM tooling, and `.cts` only for an actual
CommonJS consumer. Direct Node tooling runs on the pinned Node baseline without
a loader or build step. Its projects use NodeNext resolution, erasable syntax,
explicit relative runtime extensions, type-only imports and no emit. Browser
application/configuration projects retain bundler resolution; native harnesses
also check the DOM callbacks that Selenium serializes. Node-only tooling does
not receive browser globals. All projects inherit the strict shared policy.

API library declarations are separate from emitted syntax targets. The renderer
adds `ES2023.Array` for copying array methods available within its existing
`chrome111`/`safari16.4` targets. Native harnesses add `ES2024.Promise` for
`Promise.withResolvers` in pinned Node code. Their serialized browser callbacks
must still use APIs supported by the WebView targets; the shared type-checking
project does not establish browser API compatibility.

Native harnesses use `apps/desktop/scripts/transport-values.mts` when consuming
complete domain payloads. It validates against the existing Rust-exported output
schemas before exposing their generated types, using the pinned Ajv 2020 loader
without coercion, defaults, property removal or remote schema loading. Schemars
numeric format names remain annotations; exported type and numeric keywords
supply the schema constraints. Core retains semantic validation authority.
Dependency-free repository/bootstrap helpers keep their existing narrow checks.

The normal root Vite+ check discovers each source file's nearest project; these
no-emit projects are independent checker inputs, not declaration-build project
references. The root project checks bundler configurations and the Stylelint
bridge; `apps/desktop` checks application source; `scripts` checks Node tooling;
`apps/desktop/scripts` checks native harnesses and serialized browser callbacks;
`apps/desktop/test` checks browser setup; `integrations/playnite` checks integration
tooling; and `apps/desktop/public` checks the raw theme bootstrap. Keep new files
inside the appropriate includes and verify them through `pnpm check` (the
existing Vite+ static workflow).

CI keeps the exact validation plan in an attempt-specific artifact and publishes
its digest and compressed form as workflow outputs. The redundant uncompressed
job output is omitted to stay within GitHub’s 1 MiB UTF-16 output quota. Child
processes receive the same plan through `PORTCOVE_PLAN_GZIP_BASE64`, bounded to
96 KiB before environment propagation and 1 MiB after inflation. The transport
leaves 32 KiB below Linux’s per-string execution limit, including the variable
name. This accommodates catalog-wide changes without oversized environment
strings.
Consumers still validate the plan, digest and source bindings; compression is
only transport. Local legacy `PORTCOVE_PLAN_JSON` input remains supported, while
ambiguous transports, corrupt data and excessive inflation are rejected.

Stylelint 18 loads the typed configuration directly through Node's native type
stripping. `lint:style` selects `scripts/stylelint-config.mts` explicitly and then
checks semantic-color, important-declaration, gradient and invalid-value refusal
controls with the same configuration. The recommended selector/value rules stay
enabled; no JavaScript configuration bridge is needed.

The compatibility inventory is exactly:

| File                                     | Consumer requirement                                                                                                   | Checking and validation                                                                           |
| ---------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| `apps/desktop/public/theme-bootstrap.js` | Static HTML loads this public script before the application; Vite copies public files without transforming TypeScript. | Its public-directory project enables `checkJs`; theme bootstrap tests exercise the actual script. |

The existing CI workflow contract checks this exact tracked JavaScript inventory.
An additional compatibility file requires a concrete consumer reason and an
update here, rather than a general script or test exemption. Historical commands,
checksums and retained evidence keep their original source identities.

Native-helper declarations describe executed dependencies. Their source parser
uses native Node type stripping before the existing restricted import/URL grammar:
whole type-only imports are erased, while retained side-effect imports must still
be declared. Check-reproduction inputs belong to the checked source projects;
an erased type import is not evidence of runtime execution.

Vite+ owns the JavaScript toolchain. The root `vite.config.ts` contains format,
lint, test-project, staged-check and composite-task settings; the desktop config
owns application plugins, dev-server and production-build behavior. The exact
release is in the pnpm catalog. Inspect the resolved bundle with `pnpm exec vp
toolchain`; upgrade the release as a unit using the documented migrator.

Full frontend selection and `frontend:runtime` use `frontend:tests` to execute
the existing fresh unit task followed by the fresh browser task. A unit failure
skips browser execution; successful execution retains every maintained project.
Browser concurrency is bounded at four workers, with two unit workers. Focused unit/browser and
literal/related commands retain their existing scopes. Ordinary native TypeScript
syntax checks share bounded batches; receipt fingerprints include every selected
file's domains. Roadmap issue identity lives in `scripts/roadmap-issue.mts`, so
discovery can consume it without initializing live API and mutation tooling.
The [automation architecture record](reference/automation-architecture-modernization.md)
documents framework decisions, measurements and retained boundaries.

Use the [global Vite+ CLI](https://viteplus.dev/guide/global-cli) with environment
management enabled for development and agent setup. Its `node` and `pnpm` shims
select the exact versions declared by `.node-version` and `package.json` in each
checkout. Vite+ owns downloading and selecting these tools; Portcove does not
maintain a second Node or package-manager installation. An existing manager
providing the same exact versions remains supported.

From the repository root, explicitly provision the environment when needed:

```sh
vp env install
vp env current
vp env doctor
```

Run the existing frontend setup after cloning or pulling toolchain changes:

```powershell
./scripts/bootstrap-quality-tools.ps1 -Profile frontend
```

On Linux/macOS use `./scripts/bootstrap-quality-tools.sh --profile frontend`.
Setup installs frozen dependencies and refreshes the existing hook launcher even
when pnpm's repeat-install optimization skips lifecycle scripts. It preserves
disabled hooks and other hook managers. Use the `daily` profile instead when its
additional quality tools are needed; the selected profile's compiler and platform
prerequisites still apply.

Then use the ordinary project commands:

```sh
pnpm dev
pnpm check
pnpm test
pnpm --dir apps/desktop browser:bootstrap
pnpm test:browser
pnpm build
```

Choose test commands by their runner and evidence scope:

| Command                                              | Runner and evidence                                                                                                                                                            |
| ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `pnpm test`                                          | Vite+ `unit` project in Node; frontend logic and pure tooling tests.                                                                                                           |
| `pnpm test:browser`                                  | Vite+ `browser`, `browser-locale` and `browser-forced-colors` projects in headless Chromium; real DOM interactions and browser fixtures. Requires the browser bootstrap above. |
| `just test-ui <literal-test-file> ...`               | Exact maintained unit/browser files; reconciles every requested file with actual execution.                                                                                    |
| `just test-ui-related <literal-source-file> ...`     | Import-related unit/browser tests; an empty related selection falls back to the maintained frontend projects.                                                                  |
| `just test-ui --last-failed [literal-test-file ...]` | Developer feedback: replay complete files with recent known failures, or the full requested scope when history is unavailable. Omit files to consider all four projects.       |
| `pnpm test:native-tools`                             | Node compiler/shell integration tests; Rust probe and platform shell prerequisites apply.                                                                                      |
| `pnpm exec vp test`                                  | All four frontend projects: Node unit, Chromium browser, French/Auckland locale contracts and forced colors.                                                                   |
| `just desktop-verify --list-scenarios` / `--plan`    | Native harness inventory or execution plan; does not build or launch the app.                                                                                                  |
| `just desktop-verify --scenario <id>`                | Runs the selected scenario in the native Tauri/WebView harness with its declared fixture and observations.                                                                     |

`pnpm test` covers only the unit project. Browser fixtures, compiler/shell
contracts and native scenario observations each establish their stated scope;
they do not establish installed-package, physical-device or human acceptance.
Native scenarios can use inert fixtures; inspect the selected scenario's plan.
The [native smoke workflow](#native-desktop-smoke-tests) describes that harness.

Failed-file feedback uses Vitest 5.1's native results cache through its public
API, rather than the raw `--last-failed` flag's cached test-name filter. Replaying
the whole file includes renamed cases. Missing, incompatible, incomplete or older
than six-hour records select the full requested scope; checkout/commit and
configuration changes also invalidate older history. Added or moved tests have
no record and force that fallback. Deleted tests are excluded by current discovery;
an empty failure selection falls back to full execution. Cache paths must remain
physically inside this checkout, and the resource wrapper serializes participating
writers in one worktree. Other worktrees retain their own dependency/cache roots.
No additional test-history files or per-iteration cache namespaces are created.
The native cache is disposable with `pnpm exec vp test --clearCache`; run this
only after this worktree's runners stop. Failed-file feedback is rejected in CI
and coverage collection. Use ordinary `pnpm test`, `pnpm test:browser` and the
complete-diff validation plan for acceptance.

Vitest 5.1 also supports `--since-last-run` (`--sinceLastRun` in native CLI help),
but its modification-time selection misses backdated checkouts/copies and new
resources not loaded by the preceding run. Portcove does not enable it. Use
`just test-ui-related <changed-source-file> ...` for iterative import-related
feedback, exact files for closed selections, and full tests for shared/unknown
impact. The [1.5 evaluation](qualification/viteplus-1.5-2026-11-04.md) records
the release investigation, comparisons and deliberate deferrals.

Browser projects retain request interception: the 1.5 comparison found slower
warm runs with experimental import-map mocking. To investigate import maps with
the pinned Chromium runtime, prefix the usual command with
`PORTCOVE_BROWSER_IMPORT_MAP_MOCKS=1` on Linux/macOS, or set
`$env:PORTCOVE_BROWSER_IMPORT_MAP_MOCKS = '1'` in PowerShell. Unset it (or use
`0`) to restore interception. Browser API ports and Vite test-server ports are allocated by the
OS; Tauri's development server retains port 1420. Upstream failure-only trace
timelines complement the existing retained Playwright traces, screenshots and
bounded case/run observations, including individual retry/repeat outcomes.

Preview affected work, then choose literal files for focused feedback:

For focused frontend startup diagnostics, set `PORTCOVE_CI_METRICS_DIR` to a fresh
owned directory before using the exact/related commands below. Existing timing
records distinguish runner import, configuration/plugin resolution, project
initialization, specification selection, test execution, selection reconciliation
and runner close. Configuration/plugin resolution is one public API phase; it
does not attribute time to individual plugins. Resource admission and supervisor
setup remain separate from these runner timings. A completed API call does not
establish passing tests; execution reconciliation retains that decision.

```sh
just local-check --plan
just test-ui src/components/DetailQualificationSummary.test.tsx
just test-ui src/components/DetailLayout.browser.test.tsx
just test-ui-related src/components/DetailLayout.tsx
```

The plan describes the current diff's selected work. The exact/related commands
execute tests; they have no plan/list mode. Current shared test configuration is
`vite.config.ts`, `apps/desktop/vite.config.ts` and `scripts/frontend-tests.ts`.
Selectors retain the deleted `apps/desktop/vitest.config.ts` and
`apps/desktop/vitest.browser.config.ts` names for historical comparisons and both
rename sides, so those changes still select full frontend tests and a build.

For an exact browser timing assertion, dispatch the timed DOM events in the
browser and advance the fake clock explicitly. Vitest Browser Mode advances
fake timers while Playwright actions such as hover are pending, so an awaited
hover can consume part of the interval being measured. The tooltip fixture
parks the real pointer before mounting the triggers, then checks the 399 ms,
400 ms, and adjacent-hover boundaries with controlled events. Run that fixture
with `just test-ui src/browser/composition-feedback.browser.test.tsx`.

For an opt-in ordering diagnostic, run a small literal family with an explicit
unsigned 32-bit decimal seed:

```sh
node scripts/run-ui-tests.mts shuffled 17 src/browser/responsive-workspace.browser.test.tsx src/browser/display-recovery.browser.test.tsx src/browser/browser-fixture.browser.test.tsx
```

This is one ordinary execution, with at most 16 selected files and the existing
resource/timeout/concurrency/cleanup limits. It changes no retries. Repeat the
command with the same seed to reproduce the intended order, or another recorded
seed to explore a different order; keep every failed invocation. The command
prints seed and literal selection, checks the resolved project configuration and
reconciles all selected files. Exact/related modes retain their normal ordering.
Frontend case records include the runner's available `start_time_ms`; compare
per-file order on equivalent source/runtime/platform, retaining ties and parallel
execution as such rather than inferring a global serial order.

`test/browser-fixture.ts` provides opt-in disposal for isolated browser fixtures.
Declare storage, root attributes/style properties and viewport snapshots, and
register renderer, root, listener and scenario-transport disposal immediately
after acquisition. Disposal drains every registered resource in reverse order,
restores declared initial state even after a cleanup fails, and retains cleanup
errors. Scenario setup and interactions stay in each test. The responsive and
display-recovery families use it; a partial-setup failure control verifies restored
storage, theme, direction, font priority, viewport, DOM, listener and transport.

Package scripts resolve the installed local CLI. `pnpm exec vp <command>`
is the explicit route; `node scripts/run-viteplus.mts <command>` also runs the
installed package without a package-manager hop. These installed operations do
not require global `vp`. Bootstrap consumes the active exact Node and pnpm;
contributors using Corepack must enable/provision pnpm before setup. The pnpm
workspace disables pnpm's separate runtime and package-manager switching, so the
active environment remains the provider. Rust, drivers and other language tools
retain their existing profiles.

In controlled environments, use the official Vite+ installer with `VP_VERSION`
pinned to the catalog release, or the SHA-pinned `setup-vp` action. Keep Node
signature and archive-integrity verification enabled. Global `vp` delegates
project commands to the local release. Use `vp env current` and
`vp toolchain --global` to distinguish the managed runtime from the project
bundle. Install or switch a contributor's manager explicitly; repository setup
never changes persistent shell configuration. Frontend CI already uses
`setup-vp` with `.node-version`; Node-only jobs can continue using `setup-node`.

VS Code's recommended Vite+ extension pack includes Oxc and Vitest Explorer.
The workspace selects `vitest.rootConfig: "vite.config.ts"`, so discovery uses
the root's `unit`, `browser`, `browser-locale` and `browser-forced-colors` projects rather than
independently loading the application's production config as another test root.
Vitest Explorer resolves local Vite+ natively; no global `vp` or package-path
override is needed. Individual workspace language overrides select Oxfmt even
when user settings choose another TypeScript formatter. Rust keeps rust-analyzer.

The editor extension launches its own worker. `rootConfig` does not invoke
`scripts/run-viteplus.mts` or acquire Portcove's terminal resource/output guards.
Sequence editor tests with other work against the same checkout; use guarded
package/terminal commands for coordinated execution. Do not inject reservation
variables into editor workers.

`vp dev`, `vp check`, `vp test` and `vp build` are built-ins. `vp run <name>`
selects a configured task or package script. At the workspace root, the ordinary
app dev/build commands select `apps/desktop`; `vp -C apps/desktop <command>` is
explicit. Bare `vp test` runs the Node, browser and small forced-colors projects; browser tests
need the prefetched Chromium shell. `vp test watch --project unit` provides watch feedback. Use `just test-ui`
with literal files for exact Node/browser selection and `just test-ui-related`
for the public import graph. Failed browser
screenshots and traces remain under `.vitest` and `work/bt`.

Unit and browser projects append bounded `Frontend test case observation:` JSON
records while retaining the default human reporters. Test records distinguish
passed, failed, skipped and unfinished results, retain available skip notes and
TODO mode, duration, retry/repeat counts and bounded original errors/causes.
Suite records retain nested hook failures; module records retain collection
failures separately. A run context reports
invalid/omitted diagnostics and unhandled errors. Diagnostics cannot replace the
runner's original failure or exit.

For a failed hosted frontend job, retain the complete log and inspect a compact
excerpt before opening individual traces. With the run ID in `RUN_ID` and the
failed producer job ID in `JOB_ID`, run this command from the repository root.

```sh
mkdir -p work
log="work/frontend-${RUN_ID}-${JOB_ID}.log"
gh run view "$RUN_ID" --job "$JOB_ID" --log > "$log" &&
  jq -nRc '
    def clip($n): (strings | .[:$n]) // "";
    "Frontend test case observation: " as $marker
    | limit(20; inputs
      | index($marker) as $start
      | select($start != null)
      | .[($start + ($marker | length)):] | fromjson? | objects
      | select(.outcome == "failed")
      | {kind: (.kind | clip(16)), file: (.file | clip(160)), name: (.name | clip(160)),
         message: ((.errors | arrays | .[0] | objects | .message) // "" | clip(240))})
  ' "$log"
```

The excerpt shows up to 20 failed records and shortens displayed fields. If it
is empty or lacks the cause, inspect the failing step, invocation context, and
retained trace in the original evidence. Setup and collection can fail before
a case record is emitted.

Each invocation owns a fresh UUID; UUID plus observation index identifies a row.
Definition hashes use project, repository-relative file, location and full name;
they may repeat for repeated definitions. Runner IDs depend on registration order.
Logs retain at most 4096 records, 16 KiB per record and 4 MiB total, plus one bounded
context. Labels and errors may be truncated; unavailable source, skip reason and
duration remain unknown. Source/run labels are diagnostics, not source custody or
proof of complete selection. Retry counts describe Vitest's aggregate result;
these observations do not reconstruct individual attempts.
`pnpm --dir apps/desktop test:browser:trace-probe` succeeds only after the single
deliberate assertion fails, the runner closes without additional errors, its
fresh ZIP passes bounded structure/CRC and JSON event checks, and Chromium
decodes the explicit PNG capture. Unexpected passes, launch or shutdown failures,
missing and corrupt artifacts fail the command. All diagnostic failures and the
verified intentional failure remain retained under `work/bt`. This is a
diagnostic custody check; its success does not establish product test success.

Browser-session connection has a finite 180-second Windows budget and a
60-second budget elsewhere. This accommodates cold startup on shared Windows
storage; it does not lengthen test assertions or retry failed tests. Retain a
failed connection attempt separately from tests that actually ran.

`vp check` integrates formatting, linting and TypeScript checking. `pnpm check`
first verifies the coordinated installed toolchain and also runs Stylelint. The
shared compiler policy enables strict, exactOptionalPropertyTypes and
noUncheckedIndexedAccess across application TS/TSX, typed tests/fixtures and
runtime-specific configuration projects. There is no narrow strict project or
duplicate compiler task. Native Node scripts and their tests use Node globals
and type-aware lint rules; browser callbacks retain their actual DOM environment. Rust formatting,
Oxlint source policy, Stylelint CSS, localization, deterministic theme tests
and transport contracts retain their distinct responsibilities. `pnpm verify:frontend`
(or `vp run frontend:verify`) composes static checks and the runtime group: content/schema,
Node tests, both browser projects and an ordinary production build, once each.
Package/just/local/audit/CI consumers delegate to this graph. Audit invokes its
static/runtime groups separately for independent failure accounting.

For quick feedback after editing TypeScript, including tests and native harness
fixtures, run `node scripts/run-viteplus.mts check <literal-file> ...` before a
longer behavioral run. This non-rewriting check uses the pinned CLI and existing
analysis-resource admission. Fix reported issues, then run the focused consumer
tests; static success does not establish behavior. Local feedback remains
optional under QUALITY rather than another delivery gate.

CSS starts at `apps/desktop/src/styles/index.css`: Tailwind Preflight and the
standard cascade layers, one CSS token authority, utility-based shared controls,
and narrowly owned artwork CSS. Oxfmt class sorting reads that entry. Tailwind
generates utilities; Vite's full Lightning CSS transformer owns general processing
and minification. Production source exclusions also apply to test/scenario class
names, independently of JavaScript imports. See [the CSS decision record](reference/css-architecture.md)
and [theme contract](THEME.md) before changing this pipeline. Build output checks
consume the current build; cache restoration supplies no new visual/native evidence.

`pnpm test:native-tools` runs the separate Node compiler/shell integration
suites. They require Rust for the Windows probe and PowerShell 7 on Windows (or
the platform shell elsewhere). These integration checks retain qualification
ownership without making the pure frontend unit project require native tools.
The existing Windows qualification lane runs them through Node directly, with
pinned Rust and no frontend dependency installation.

Vite Task owns build execution and restoration. The build adapter first removes
only its ordinary, physically confined `apps/desktop/dist` directory: Task restores
cached files but does not remove unrelated extra output. This preserves Vite's
empty-output behavior. Linked output directories are refused, and failed builds
retain their newly produced output for diagnosis. Native artifact observations
never authorize skipping a task or count as fresh native execution.

Vite Task owns production bundle execution and `dist/**` restoration. Ordinary
`pnpm build` and the Tauri/native verification boundary use that task while
filtering signing inputs. `pnpm build --fresh` forces upstream `--no-cache`.
For a new CPU profile and Vite configuration logs, run from the repository root:

```sh
pnpm build --profile --debug config
```

The adapter accepts only `--fresh`, `--profile [name]`, `--debug [features]` and
`--filter <substring>`; value options also accept `=value`. Profile names are
portable basenames of at most 64 letters, digits, underscores or hyphens, beginning
with a letter or digit, excluding Windows device names (default `build`). Debug features are comma-separated Vite
names/patterns, for example `config,transform` or `*`; bare `--debug` enables all
Vite logs. `--filter` requires `--debug`, for example
`pnpm build --debug config --filter css`. Empty values, duplicate flags, positional
arguments and all other options are rejected. No configuration/root/output override
is forwarded.

Every profile/debug request forces task execution with `--no-cache`, retaining
the signing filter, resource admission, output confinement and supervisor cleanup.
The printed unique `work/frontend-diagnostics/run-*/` directory owns `build.log`
(both child streams) and the requested `<name>.cpuprofile`. Logs go to that file;
failed runs retain their logs and partial outputs. Inspect the log for errors and
load a completed profile into a CPU-profile viewer. An interrupted build may not
finish a profile. Ordinary builds retain their existing caching behavior.

Raw `vp build` does not apply the signing filter. Checks and tests execute fresh;
local/audit UI receipts cannot skip them, and a restored bundle is not a new
native or acceptance observation. Specialized native code fingerprints actual
inputs/outputs without deciding frontend reuse. Cargo still executes because
compiler observations do not seal SDK/system-provider inputs. Inspect upstream
`vp run --last-details` for cache decisions. Cross-run hosted result sharing
remains off; no personal runtime configuration is changed.

`just` remains the cross-language entrypoint for Rust, qualification, source
selection and guarded delivery. It delegates frontend work to this toolchain;
there is no second frontend task graph. Packaged Portcove users need neither
Node nor Vite+. The Tauri frontend-build task strips signing credentials before
launching Vite, while native signing retains its own environment.

## Early commit feedback

The supported Vite+ dispatcher replaces Husky and the repository's preflight
launcher. Dependency installation runs a narrow scope adapter for the supported dispatcher;
run `pnpm hooks:install` to refresh it and `pnpm hooks:status` to inspect it.
Vite+ 1.2 writes hook preferences to common Git config (`--local`). In a
repository with `extensions.worktreeConfig`, the adapter asks that exact local
CLI to generate its dispatcher in an isolated scratch Git directory, then installs
those generated files and writes only this worktree's preferences. It preserves
sibling configuration and explicit disable choices. It owns no staged-file policy. The
project-owned `.vite-hooks/pre-commit` checks staged whitespace, Node test
registration and affected indexed catalog coherence, then runs
`vp staged`. Its standard `vp check --fix` workflow formats, lints and stages
safe fixes while lint-staged's backup and partial-staging isolation remain on.
When any staged path ends in `.rs`, it also runs one read-only
`cargo fmt --all -- --check` through the storage wrapper and refuses the commit,
without rewriting files, until `cargo fmt --all` is run.
Review the resulting diff before committing. Required CI and separate review
remain independent gates.

Hook installation captures the stable pinned Node executable in an ignored,
checkout-local launcher. Git hooks and their children use that runtime even when
an editor's Git environment has no Node on PATH. Re-run `pnpm hooks:enable` with
the pinned runtime active after installing or moving it; missing or mismatched
setup refuses the commit with that repair instruction. The installer changes
neither the generated Vite+ dispatcher nor persistent machine/user PATH.

`node scripts/catalog-staged-check.mts --staged` reads the per-ID source records,
shared source tables, generated projections and independent compatibility fixtures
from the Git index. It shares the generator's authoring projection and
independent compatibility expectations, preserves partial staging, and never
regenerates or stages files. Unrelated commits skip this optional local check.
`node scripts/catalog-staged-check.mts --resolve-conflicts` is the separate,
explicit repair for merge or rebase conflicts in generated catalog aggregates: when
only generated aggregates are unmerged it runs `generate-catalog.mts` and stages
every generated output, and it refuses, changing nothing, while an authored source
or any other path is still conflicted or if regeneration fails.

Existing foreign hook managers are preserved by the installer. To replace an
old Portcove Husky hook, inspect `git config --show-origin --get core.hooksPath`,
then explicitly enable `pnpm hooks:enable` in that checkout. In a linked
worktree inspect both common and worktree config scopes: an existing
worktree-specific Husky value can shadow a new common dispatcher. Only replace
the verified Portcove-owned value. Use `pnpm hooks:disable` for a persistent checkout
opt-out; `VP_GIT_HOOKS=0` is a process-scoped opt-out for non-development commits.

The same installed local CLI works in noninteractive editor commits. A failed
check restores the original staged/unstaged state. Preserve any reported recovery
stash after an interrupted or failed restoration. No hook can guarantee cleanup
after power loss or forced termination.

## Coordinated upgrades and rollback

Renovate automatically proposes eligible primary `vite-plus` catalog releases.
The proposal selects an exact target; a primary-only manifest/lock bump is
intentionally not merge-ready. Ordinary `pnpm check` compares the selection,
installed bundle, exact core alias, Vitest, browser provider and catalog-preserving
overrides. React, Tailwind and Playwright retain their independent
reviewed update paths. Security alerts remain visible and follow the same
compatibility discipline.

Complete each proposal through the existing Codex issue/PR delivery process:

1. Refresh proposal head, target, owning issue and actual writers. Select the
   exact supported release from its official notes. Identify and verify the
   pre-proposal base commit and its manifests, catalog and lockfile. Do not run
   the migrator against an already bumped proposal or rely on stale node_modules.
2. Create a clean owned worktree at that verified pre-upgrade commit. Run
   `pnpm install --frozen-lockfile` there. Preserve input/source identities;
   keep the proposal and unrelated checkouts intact, without resetting their work.
3. From that root, run the target migrator before updating project dependencies
   (replace SELECTED_VERSION with the selected exact release):

   `pnpm --package=vite-plus@SELECTED_VERSION dlx vp migrate --no-interactive --no-agent --no-editor --no-hooks`

   Existing Vite+ projects take the upstream version-only migration, not --full.
   Inspect every manifest, catalog, alias and override. Match the directly consumed
   browser provider to the target's bundled Vitest; verify every upgrade even when
   the migrator updates it automatically. Coordinate the trusted Pack identity
   in `scripts/release-controller-tools.mts`. Run the fixed controller Pack
   identity test before publishing the upgrade.

   `node --test --test-name-pattern="fixed controller Pack identity" scripts/release-controller-tools.test.mts`

   Qualify the existing public controller tool build fixtures on Linux and
   Windows. The builder, manifest producer and validator require that exact
   identity.

4. Preserve the 1440-minute/non-strict pnpm policy and remove migrator-added
   `minimumReleaseAgeExclude` entries for the bundle. Preserve allowBuilds
   restrictions and worktree hook/signing adapters. Run
   `pnpm install --frozen-lockfile` against the final manifests and lockfile and
   record its successful exit before publishing the candidate. If pnpm's
   frozen-install policy rejects a release that is still too young, record the
   release-age wait and defer the push until the package is eligible and the
   same command passes. Inspect `pnpm exec vp toolchain`, then run checks,
   units/browser tests, build, affected cache/portability checks and invalidated
   native acceptance.
5. Commit the coherent result in that worktree. Integrate it into the owned
   proposal branch through normal Git merge and explicit conflict review, keeping
   the verified complete manifest/lock result. Before the first upgrade push,
   run the hosted selector `node scripts/select-ci-plan.mts` locally with the
   candidate's full committed diff. Use `GITHUB_EVENT_NAME=pull_request`,
   `PORTCOVE_BASE_SHA` set to the reviewed target, `PORTCOVE_HEAD_SHA` set to the
   candidate, and `GITHUB_SHA` set to the candidate if it already includes the
   target or to the locally composed merge commit. Set
   `PORTCOVE_FAST_VALIDATION_ACTIVATED=true` and
   `PORTCOVE_PROSE_POLICY_ACTIVATED=true` as in the ordinary PR workflow.
   Create `work/ci-plan` and set `GITHUB_OUTPUT` to an absolute file path there
   to capture the selector's workflow outputs. Check
   `work/ci-plan/validation-plan.json` for the expected obligations across the
   full diff, including changes brought in from the proposal branch. Obtain
   separate non-writing review, complete required CI on the published head, then
   perform the guarded merge and remote readback.

Repository postUpgradeTasks are not used: arbitrary commands are blocked by
Renovate's default hosting policy, and no administrator allowedCommands support
has been established here. Automatic proposals plus existing Codex delivery need
no paid host, new monitor or persistent coordinator.
`node scripts/viteplus-renovate-probe.mts ENGINE_DIRECTORY` inspects extraction,
resolved presets and ordinary/security rules with the verified 44.156.3 engine.
It is local engine evidence, not a future hosted-proposal observation.

The isolated 1.1.0-to-1.2.0 exercise retained pre-upgrade manifest/lock hashes,
rejected a real primary-only installed proposal, reconstructed a clean workspace
from those inputs, ran the target migrator, and passed compatibility, frozen
install and a runner test. It validates this completion path without waiting
for a release. Consult the [upstream upgrade guide](https://viteplus.dev/guide/upgrade-project)
when the target migrator changes.

Rollback is a normal reviewed Git revert of the migration commits followed by a
frozen install of the restored lockfile. Keep unrelated work and failure evidence.
Do not uninstall machine-wide Node, pnpm, other runtime managers or user data.
If the clone had Vite+ hooks enabled, use `pnpm hooks:disable` and run the restored
hook installer after reinstalling. A global Vite+ install may remain: the restored
project scripts and dependencies own the repository's behavior.

## CI timing diagnostics

Ordinary Rust, frontend and contract jobs publish diagnostic timing artifacts and
bounded job summaries. `PORTCOVE_CI_METRICS_DIR` enables versioned per-phase JSON;
without it the helper writes nothing. Reports retain source/checkout, run/attempt,
job/runner, selected test counts and observed cache outcomes. Setup action timings
remain in the saved job step inventory. Rust's first inventory includes workspace
compilation. Local multi-group impact selections prepare the pinned nextest binary
list and Cargo metadata once in `rust-inventory-metadata`, then independently list
the complete scope, each group and their union from those private snapshots. The
snapshots are checked for mutation and removed when that invocation settles;
local test execution retains normal compilation. Single-group local selections
retain their original listing path.

Ordinary Windows CI compiles the workspace targets once, inventories the selected
tests, and transfers a pinned nextest archive to one through eight workers.
`scripts/windows-rust-tests.mts` balances the current test identities using bounded
historical timing hints from `.config/rust-test-timing-hints.json`; hints affect
scheduling only. Refresh them by dispatching the `Refresh Rust timing hints` workflow with a recent
hosted CI run ID: it downloads that run's `runtime-diagnostics-windows-*` artifacts and
uploads the regenerated file as the `rust-test-timing-hints` artifact (read-only; commit
it through the ordinary pull request route). The generator covers only the test
binaries the source run executed, and impact selection often runs a subset. Use a
run whose Windows partitions executed every workspace test binary, or keep the
committed entries for each binary the run skipped and name both sources. The same generator runs locally with
`node scripts/rust-timing-hints.mts generate <junit.xml>...`; `summary --timeout SECONDS`
lists tests near a timeout, and CI prints that list for each Windows partition. The independently discovered current inventory owns coverage,
including new tests without a timing hint. Each selected test belongs to exactly
one nonempty partition. Workers verify the source, run and attempt, validation
plan, compiler, nextest version, input digests and archive digest, then check the
complete and selected inventories after remapping the extracted binaries. A
missing or mismatched artifact or test inventory fails visibly.

The `hosted-windows` profile uses four test slots and one automatic retry;
local execution retains two slots and zero retries. Only exact cases that
conflict with any concurrent disk or process work reserve every slot through
`num-test-threads`; contending lifecycle families run one case at a time in
serial nextest test groups. Live transport validation runs alongside the archive producer
and workers. Its CLI and headless exporters share one explicit build and run from
Cargo's executable artifacts; native Desktop parity retains its separate feature
build. The required `rust` result waits for the build, all workers and transport
validation. Qualification profiles and jobs retain their separate coverage.

Intel qualification artifacts also retain `intel-host.txt` (logical/physical
cores and CPU model) and `intel-resource-usage.txt`, produced in the C locale by
macOS's bundled `/usr/bin/time -lp` around the unchanged hash qualification command.
Their source, run, attempt and worker attribution comes from the existing result
artifact and request receipt. Elapsed/user/system times, context switches and
block I/O operation counts describe the complete command, including setup and
reporting; block counts are not byte throughput or device utilization. Retain
queue, cache, archive, discovery, testing and cleanup phases separately. These
observations establish neither per-family independence nor a measured speedup,
CPU/I/O cause, or native acceptance.

Inventory/build, archive creation, transfer/setup, partition execution and
transport build/run phases must be included when assessing total feedback time.
Retain queue delay, cache state and summed runner time separately from elapsed
critical-path time. The complete Rust feedback goal of less than ten minutes is
a measurement target, not a new timeout or permission to omit coverage. Existing
finite CI envelopes remain in force; the retry policy is owned by
[timeout calibration](QUALITY.md#autonomous-test-timeout-calibration).

On schema drift, the Windows transport and full Linux Rust-quality jobs may
retain a `transport-schema-drift` diagnostic for seven days. It contains the
differing canonical JSON from the same Rust exporters and a manifest with
run, attempt, job, checkout commit, tree, byte counts and SHA-256 digests. The
diagnostic keeps the original parity failure and does not change generated
files or supply release evidence.

The remaining full-workspace native/Intel and Windows workspace-other qualification
jobs use `scripts/qualification-nextest.mts` with their original package scope,
partitions, default profile and archive/remap inputs. It verifies pinned Node and
nextest, retains complete compiled and selected inventories, and joins original
libtest JSON outcomes to selected case identities through the shared reporter.
Each fresh `work/test-results/qualification-*` packet retains raw inventories,
request context, outcome stream, hashes and separate inventory/execution timings.
Always-run artifacts retain these packets after failure. Ignored/filter-match
records and whole-binary exclusions remain dispositions rather than executions;
source declarations absent from a platform's compiled inventory remain unknown.
No cold-cache, speedup or additional native-product acceptance follows from these
reporting records.

Use `node scripts/ci-metrics.mts summarize DIRECTORY` for downloaded reports.
Browser bootstrap records executable presence before provisioning, the installed
Playwright package manifest digest/version and its exact relative Chromium
Headless Shell executable revision from the pinned runtime registry. A changed or
unavailable registry reports `unknown`; full Chromium is not a substitute.
Presence does not prove a usable cache: the pinned installer
and actual browser readiness check still run. Separate `browser-bootstrap:install`,
`:launch` and `:close` timings retain their own outcomes, including failed phases.
Installation timing includes cache verification and any browser/companion download;
it is not an isolated network-transfer measurement. The ready record carries the
launched Chromium version. Existing fast metrics and separate full/contributor
artifacts retain these diagnostics even when a later step fails. Use matching
source, runtime, platform and cache observations before comparing cold/warm cost;
no browser-cache reuse or performance gate is implied. Local capture uses an
absolute `PORTCOVE_CI_METRICS_DIR` for the existing bootstrap command.

The Node contract reporter appends bounded `Node test file observation:` JSON
records with the runner's file and entry-file identities, duration, outcome and
separate test/suite/skip/TODO counts. Its invocation context includes runtime,
platform and available outer-run labels; invalid or omitted records stay visible.
Aggregate summaries are excluded. These diagnostics do not establish selection
coverage, source custody or acceptance. Keep file durations separate from command
wall time and resource queueing; overlapping file durations are not critical-path
latency. The existing five-second slow-case report and original test exits remain.

`Node test case observation:` records separately retain each test, suite or failed
worker result, measured duration, skip/TODO reason, worker exit/signal and bounded
original error/cause messages and stacks. Timeout and AbortSignal results retain
Node's cancellation category and original failing event. Repository paths are
relative to the invocation root. Definition
IDs describe source locations and names; repeated or parameterized definitions
can have several instances and must not be deduplicated. Node test/parent IDs and
sibling ordinals support instance correlation; they are not source attestations
or guaranteed identities across changed registration order. The invocation ID
and observation index identify each retained row. Compare matching source,
runtime, platform and selected inventories before joining equivalent executions.
The case context reports invalid/omitted counts and retained bytes. Limits are
4096 records, 16 KiB per record and 4 MiB total; file summaries remain separate.
Diagnostic collection failures retain the original runner output and exit status.

Registered root Node suites and hosted/local root contract callers use
`required-node-test-reporter.mts` to check execution separately from diagnostics.
It retains requested literal files and name/skip filters, reconciles actual case
instances with native file summaries, and rejects a family with no executed
cases, including a skipped-only family invoked outside its execution route.
Individual intentional skips remain visible alongside runnable cases. File and
worker wrappers and suites cannot stand in for executed cases.

The execution packet's `complete` field concerns this file/count reconciliation;
case identity details remain in the separately bounded case observations. Complete
pre-execution discovery and dynamic case selection remain explicitly unavailable.
The guard drains original output before checking its extra requirement, preserves
primary native failures, and bounds inventory storage to 512 files and 16384 case
instances. Invoke required platform families through their owning platform route.

Selected Rust impact unions, the ordinary workspace runner and hosted Windows
partitions join nextest's `libtest-json-plus` 0.1 terminal outcomes to their
independent selected package/binary/test identities. Human stderr and original
JSON remain visible. `Rust test case observation:` records retain outcome,
duration and bounded failure details; `Rust test execution inventory:` records
separate the selected listing, selected identities, executed cases, ignored
classifications and missing results. Complete workspace discovery remains with
the selecting caller. Ignored declarations have no measured case duration or
available declaration text; start records and repeated suite chunks do not
count as executions. A successful native exit with missing, duplicate,
contradictory or malformed results fails the join. An original failing status
or process error remains primary. Native JSON is bounded to32MiB and selections
to16,384 cases. With the hosted profile's single retry, pinned nextest names
a retried case's final terminal event `name#N`; the join binds it to the plain
discovered identity, records `nextest_attempt`, lists passes after retry under
`flaky` and prints them to stderr. Generic manual nextest commands retain their
separate native reporting; these selected-caller records do not claim that route.

The always-selected Node contract quartet retains decision and environment-isolation
assertions. Its real child-timeout and subprocess-metrics fixtures run separately
in `ci-baseline-execution.test.mts`: relevant baseline/metrics/runtime changes,
existing explicit baseline-test consumers, broad hosted fallbacks and full local/CI
qualification retain them. Their finite budgets, failure assertions and cleanup
remain unchanged. Measure the quartet and the full fixture union separately;
moving a deliberate timeout wait does not establish a general hosted speedup.

CI health reports cancelled attempts' observed summed runner seconds and failed
jobs separately from successful-duration cohorts. Missing runner timings
and unmeasured non-skipped jobs remain explicit. Observed runner time is not a
billing total, and an API cancellation does not establish supersession or
flakiness; its cause remains unclassified.
The delivery watcher records initial queue delay separately from workflow start
through completion of the five required contexts. Missing measurements stay
unavailable. Cache warmth comes from reported restore/reuse outcomes, not attempt
numbers or short duration. Failed diagnostics preserve the original command exit.

Assess the five-minute goal on the next three genuine focused hosted changes with
observed relevant cache hits. Keep cold, broad and unknown-cache observations
separate and link evidence on #1104. Instrumentation delivery alone proves no
hosted speedup.

### Coordinator fixture setup and cleanup observations

The slow report-repair integration case observes its temporary directory,
independent Git source, initial checkpoint, version preparation and actual cleanup
through `Coordinator fixture phase:` JSON lines. Started/completed/failed states
retain the last completed and failed spans, so successful cleanup does not erase
the preceding setup failure. Each line is bounded to 4 KiB and uses fixed phase
labels; fixture paths, commands, credentials and error payloads are excluded.

The context identifies the test label, worker PID, runtime/platform and available
source/checkout labels. File concurrency remains unknown unless explicitly supplied
by the owning recipe; the observed Node worker context is retained separately.
These labels are diagnostics, not source custody. Clock/writer failures cannot
change an operation's result, original error or cleanup. Phase clocks never supply
product deadlines. Correlate phase timestamps with the original runner failure;
the last observed marker alone does not establish its cause. The retained earlier
incomplete Windows run has no such phase evidence and cannot be reconstructed.

## Generated GitHub text

Use `node scripts/github-body.mts --help` for guarded file-based issue/PR edits,
comments and PR creation. Issue intake continues through Roadmap. For example:

```powershell
node scripts/github-body.mts issue-edit --target 1685 --body-file work/candidate.md --previous-body-file work/original.md
```

The preimage file must be an exact UTF-8 copy of the fetched remote body. The
helper reads the candidate once, rejects malformed UTF-8, lone CR and unexpected
control characters, then submits structured JSON through stdin and verifies the
returned identity and body. Markdown, Unicode, tabs and LF/CRLF are preserved;
an encoding BOM is consumed. Candidate, preimage, mutation and readback evidence
remain under `work/github-body`. A changed preimage stops the edit; ambiguous
writes require remote reconciliation before any retry. Specification rewrites
still preserve dated linked history through the owning Roadmap workflow.

Durable Roadmap specifications also pass the doctor's selected-record planning
rules against the affected issue's live Project fields before `issue-edit`
publishes them. Canonical port and origin markers must survive a rewrite;
identity changes use the explicit Roadmap normalization route. Project fields
remain the planning authority and the merged catalog remains the support
authority. The port renderer preserves a research declaration independently of
ordinary prose. A proposed removal of the required declaration fails before
publication.

Use `node scripts/roadmap-edit.mts --spec-file work/rewrites.json` for a batch.
The JSON array contains `{ "target": 168, "body_file": "work/candidate.md",
"previous_body_file": "work/original.md" }` entries. All candidates and live
Project observations pass preflight before the first write. Each write still
refreshes its exact preimage; concurrent changes can stop a partially applied
batch. The input/configuration-bound metadata journal and immutable candidate,
mutation, readback and failure evidence stay under the Git common directory's
`portcove-locks/body-edits/`. Logical batches are independent of issue count.
Preflight, attempted writes, verified readback, final reads and per-issue planning
checks resume automatically after a positively observed quota reset, releasing
operation locks while waiting. Unknown capacity and original HTTP failures stop;
an ambiguous write is never resent without exact desired-state readback. Body
files are read lazily with bounded regular-file checks. Reusing one authenticated
client avoids a doctor subprocess or complete inventory per issue. Final receipts
name the observation interval and keep global health unevaluated. Related
Project release-planning changes retain `set-many`'s explicit full-check scope.

For generated JavaScript, save an owned `.mjs` file or pass source through stdin.
PowerShell's literal here-string preserves backticks and dollar signs:

```powershell
@'
console.log('Literal `roadmap` and $(text)');
'@ | node --input-type=module
```

For update/scan harness engineering, read [native IPC probes](reference/desktop-ipc-probes.md).

## Bounded GitHub metadata and retained CLI execution

The configured Octokit integration in `scripts/github-client.mts` collects each
metadata body under a byte cap before SDK parsing, defaults to 16 MiB and a
15-second request deadline, and retains an original monotonic operation deadline.
A supplied collection deadline can shorten that request limit but cannot lengthen
it or renew an exhausted logical request.
The production `capture-port` path uses asynchronous REST inventory and intake;
Aqua, handoff evidence, postmerge metadata, repository settings, CI-health,
Roadmap inventories and mutations, body edits, delivery checks, source provenance,
discovery and upstream preparation use the same factory. Ordinary pagination uses the SDK iterator while
preserving raw response/count evidence and refusing synthetic empty results for
HTTP 409. API-version headers remain owned by each caller. Configured upstream
observation, fresh repository identity and checkpoint recovery also use the SDK,
retaining their existing cache and completeness owners. Catalog health uses that
SDK factory; remaining release caller families retain their bounded transports
during #4319.
Controller wake and the inert job-token dispatch fixture use asynchronous fixed-repository
SDK operations, with frozen dependencies installed from the trusted selected checkout
before credentialed scripts. Installation remains charged to the original provider-job
55-second deadline. Complete acknowledged-run responses are retained before deadline
refusal; incomplete streams supply no successful response evidence. Dispatch remains
one attempt, with no automatic retry or release activation authority.
Historical checkpoint and hosted native custody read exact attempt, job and
source metadata through the SDK, retaining each proof's original deadline and
the shared source/job request budget across later readback. Signature
verification retains its separately bounded attestation subprocess.
The verified publication controller uses SDK reads for its original provider job
clock and retained upload locator, keeping the existing journal readback order.
Publication result custody shares the bounded source, attempt, job and artifact
metadata reader; refreshing its proof can only shorten the original deadline.
Immutable Release custody also uses fixed SDK reads. The Release owner still
requires the draft-inclusive inventory, exact version tag and asset readback
before accepting an effect or reconciling an ambiguous mutation. Its fixed
create, asset upload and publish effects use one SDK dispatch with the separate
publication token. Redirects are refused, risk expiry is checked at dispatch,
and a response alone never establishes settlement. Archive bytes remain with
their existing owners.
Signing-output and TUF role custody use the same SDK reader for sequential
attempt, job and artifact checks around byte custody. A later role refresh
can tighten the original deadline; archive reads and attestation keep their
existing bounds and private execution environment.
The maintained report
publisher now uses SDK metadata operations and awaited replay/readback. Its trusted
main checkout installs frozen dependencies before the credentialed steps. Existing
artifact-byte downloads remain staged acquisition work under the same owner.
GitHub's run artifact list lags a just-finished upload, so the publish step re-reads
its own uploaded state for up to six waits (60 seconds) while the list or archive
lookup is 404, the list omits the artifact or it reports a total that differs from
its items. It publishes only after
the read-back bytes equal the candidate. Exhaustion names the collection and both
numbers; the unchanged pointer lets the next publication replay the same receipts.

Eligible reads have at most three total attempts; writes run once and require
authoritative reconciliation after ambiguity. Reusing a logical request policy
preserves exhausted allowances across recovery. Intentional inventory stability
observations remain separate reads charged to the operation budget. Secondary
limits defer across REST and GraphQL, using provider waits or increasing
60/120-second fallback waits, subject to the original deadline.

Explicit credentials never fall back to another source. Anonymous clients never
inherit credentials. Eligible local tooling selects `GH_TOKEN`, then
`GITHUB_TOKEN`, then resolves an existing `gh` login once per command; workflows
must supply their credential. Retained attestation verification has its own
bounded subprocess helper and cannot invoke `gh api`. Source-report and SBOM
attestation verification use that retained path with the captured reader environment,
original coordinator deadline and existing output limits. Timeout or output-limit
failures cannot publish complete-looking proof; bounded diagnostics redact credentials
before truncation. Pinned native verifier owners remain separate. Intel artifact cleanup is
an explicit-credential workflow client: it completes each scoped SDK inventory
before deletion, rereads identity and sends one DELETE followed by authoritative
readback. Its trusted main workflow installs the locked packages before the token
step. Existing cleanup eligibility and workflow permissions remain authoritative.
Audit receipt discovery uses command-scoped SDK metadata reads and awaited
identity/readback before importing evidence. Publication-source custody uses
fixed SDK Git-object reads and pure queries with the captured job-reader token;
exact object hashes, source closure and candidate-execution restrictions remain
with the materializer. Trusted controller bundles include the locked SDK and
refuse external runtime package imports. Native Check locator discovery awaits
fixed source/App SDK reads, preserves complete stable inventories and returns inert
locators only. Report authentication and native acceptance remain separate. Pages
deployment creation and status readback use the configured SDK with one attempt
and the existing final pre-POST guard. Recovery awaits provider/public-byte/provider
observations and never treats absence as proof of no effect. Artifact-byte acquisition
retains its existing bounded helper until its caller family migrates. The discovery
worker now admits GitHub only for its original artifact ZIP byte route; external
GET/HEAD provider reads remain separate from GitHub metadata.

Discovery verifies its loaded bootstrap plus package manifests, lockfile,
workspace and runtime inputs before and after refresh and dependency installation.
A changed input requires restarting with current main. Frozen dependency setup
uses the existing managed resource path, disables install hooks and receives no
GitHub credentials; the SDK/session import and credential resolution follow it.
The pre-install closure contains only repository modules and Node built-ins;
checkpoint locking and canonical JSON hashing do not load the observer network client.

Transport evidence is scoped to the command and distinguishes dispatched
attempts. REST inventory owns cache validation and completeness. GraphQL callers
needing headers use the raw configured SDK request path, without another request
or a global last-response slot. Unsafe numeric JSON identifiers are refused
before persisted JSON/hash boundaries rather than silently rounded.

A timed-out mutation may already have reached GitHub. Delivery still requires
remote state readback before any retry; unavailable readback remains unknown.

Public operation errors retain the existing `code` and `message` fields. The
shared sanitizer reads those fields without serializing thrown objects, SDK
requests/responses or nested causes. It removes complete authorization values,
supported GitHub token forms (including variable-length stateless installation
tokens), URL credentials and sensitive query values. Credential-scoped callers
can additionally supply known secret values for prefixless/encoded redaction.
Safe provider explanations remain available; structured status, request and
quota evidence stays with the owning operation's existing evidence contract.

## Hosted Cargo dependency validation

The existing Deep audit workflow's `local-check` operation accepts an optional
`dependency_binding` containing canonical compact JSON. Without it, the strict
authority check, including byte-identical `Cargo.lock`, is unchanged. This opt-in
profile supports one independently reviewed registry package update, not changes
to validation policy, tools, features, dependency sources or arbitrary execution.

The binding names `package`, `from_version`, `to_version`, `from_checksum`,
`to_checksum`, `lock_sha256` and `manifests`. Each manifest entry names `path` and
`section` (`dependencies` or `dev-dependencies`). Only the existing release-tools
and desktop Cargo manifests are supported. Full immutable source, comparison
base, merge-base, separate controller and ancestral authority revisions remain
required; a candidate cannot appoint itself authority.

The controller permits only the named existing registry lock record's version
and checksum tokens and the matching simple version tokens in the declared
existing manifest entries. All other repository bytes and regular file modes
must match the trusted authority. Transitive changes, extra paths, renamed or
removed files, features, Git/path dependencies, root manifests, helper changes,
duplicate or ambiguous bindings and lock digest mismatches fail closed. This is
an exact transformation of trusted bytes, not permissive TOML normalization.
The narrow profile rejects multiline TOML strings and noncanonical CRLF inputs
so table-shaped description text cannot be mistaken for a dependency entry.

Preparation validates before provisioning; execution repeats the validation and
digest check before and after literal `just local-check --fresh`. Existing pinned
tools, guarded storage, environment sanitation, read-only job permissions and
owned cleanup remain in force. Logs bind the reviewed dependency data and source
identity to the actual execution. Required checks, independent review and
current-target reconciliation remain separate merge obligations. A later source
or relevant target change does not inherit this receipt automatically.

Changes to this controller require the applicable qualification under [QUALITY](QUALITY.md#required-hosted-baseline) and
independent review. The new dependency profile cannot qualify its own authority
changes or replace required literal locked commands with a broader audit claim.

`just doctor` reads the current host and emits a concise prerequisite report.
Use `just doctor --profile desktop` when native desktop automation is required.
`just doctor --json` emits format version 2: workspace, platform, selected profile,
tools, resolved checkout-cache paths, storage, and Windows compiler candidates.
Required missing or mismatched tools and storage failures return exit 1. Optional
tools do not block readiness. Raw subprocess output and environment variables are
not dumped. The command does not install tools, create output directories, or
modify host configuration. Every missing cached prerequisite includes a safe
bootstrap command in the human-readable or JSON report.

The doctor reads `.node-version`, the repository package-manager declaration, the
Rust quality manifest, `.aqua-version`, `aqua.yaml`, and the PowerShell resource
pin. On Windows it reports MSVC installations and PATH candidates; this is not
proof of Cargo's auto-selected linker. Inspect a verbose native build when
compiler selection matters. Keep each worktree's Cargo target separate and use
the existing development-storage wrapper for heavy commands.

Selective development uses the shared capability map in
`scripts/development-capabilities.mts`. Observe a requested profile with
`just doctor --profile frontend|core|daily|native-desktop|native-drivers`; observation never
acquires tools or dependencies. Existing `standard` and `desktop` defaults retain
their legacy behavior. Profile readiness is prerequisite evidence; it does not
prove a build, test run, fresh execution task, cold acquisition or native session.

| Profile          | Required capabilities                                                                                                                                                                                                                                                                                                                  |
| ---------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `frontend`       | Pinned Node and pnpm, installed root and desktop frontend dependencies; Windows/Linux also use pinned rustc and its platform linker for cached process containment.                                                                                                                                                                    |
| `core`           | Pinned Rust/Cargo, rustfmt and Clippy components, pinned cargo-nextest. Direct Cargo development does not require Node, frontend dependencies or Tauri.                                                                                                                                                                                |
| `native-drivers` | Windows-only pinned Node/Rust/Cargo, pinned tauri-driver and an authenticated Microsoft EdgeDriver matching the installed WebView2 runtime. No frontend installation, hooks, Aqua, analyzers, nextest or build/native acceptance is implied.                                                                                           |
| `daily`          | Frontend and Core, Git, PowerShell, pinned Aqua and its verified Ruff/ShellCheck/actionlint payloads, all required Cargo tools from the quality manifest, and PSScriptAnalyzer on Windows.                                                                                                                                             |
| `native-desktop` | Daily plus platform build prerequisites, tauri-driver and the platform driver; Linux also requires Xvfb. Missing or unverified platform capabilities fail this requested profile. Windows observes installed compiler/linker paths; this does not prove Cargo selection. Linux/macOS driver identity remains unverified by this slice. |

Explicitly provision only the requested supported profile with
`./scripts/bootstrap-quality-tools.sh --profile frontend|core|daily` on Linux/macOS,
or `./scripts/bootstrap-quality-tools.ps1 -Profile frontend|core|daily|native-desktop|native-drivers`
on Windows. These setup planners use Node to read the shared map and existing pin
files; this launcher prerequisite does not make Node a prerequisite of direct
Cargo commands. Validation commands that execute Node wrappers still require
Node. Selective profiles cannot be combined with legacy deep/desktop switches.
Frontend setup uses the pinned package-manager declaration and frozen lockfile;
Core setup selects the existing Rust pin/components and cargo-nextest only.
Daily keeps existing Aqua checksum/attestation and Cargo cache boundaries.

On pull requests, the Linux package-ownership rehearsal's cheap selection job
skips the DEB/RPM build when only dependency manifests or lockfiles changed and
their packaging closure did not: the `@tauri-apps/*` npm graph, and the Cargo.lock
entries of the Desktop crate, Tauri, its WebView/window/dialog crates and the
GTK/WebKit stack. Any other changed path, a new lockfile format or a parse failure
keeps the rehearsal. A newer pull request revision cancels a superseded run.
The rehearsal gives its packaging-prerequisite APT install
a finite 600-second budget within a 30-minute step. The longer step covers the
existing bounded index/mirror fallback and cleanup; an interrupted install still
refuses a retry. Package/runtime assertions and the 45-minute build-job limit
remain unchanged. This disposable rehearsal opts into the helper's Ubuntu
archive mirror before installation, avoiding the observed slow Azure route;
other callers keep their configured-mirror default. The helper rewrites only
the exact Azure host and Ubuntu root in the selected Ubuntu source and runner
mirror list. A pass establishes completion, not a measured mirror performance
improvement.
The hosted native prerequisite selects `native-drivers` to avoid provisioning unrelated
development tools. It preserves driver pin/hash receipts, Microsoft Authenticode-before-execution,
actual runtime matching, cache promotion and the selected doctor's readback. EdgeDriver
acquisition for x64 and arm64 uses the same bounded Microsoft downloader and ZIP
inspector as the source builder: a 30-second, 32MiB HTTPS response with no redirect
or content encoding, then complete fixed binary/license inventory, 96MiB expanded
limit, CRC and path/link checks before create-only extraction. The ordinary
bootstrap still verifies Microsoft Authenticode before executing the driver's
version probe and owns cache promotion; archive integrity grants no execution or
production authority. Tauri driver cache/receipt reuse and its existing optional
cargo-binstall or Cargo install route retain their original outer supervision;
these EdgeDriver bounds do not describe that separate acquisition. Its
checkout state records the expected Aqua location without claiming that Aqua is installed.

Native setup remains platform-scoped: the PowerShell route provisions existing
Windows drivers; the POSIX bootstrap refuses native setup with the existing
approved platform route as its remedy. A platform observation or fixture never
substitutes for actual native qualification. Required missing tools, failed
acquisition and partial profiles return failure; previously verified cache/state
and unrelated shims remain intact. Git and PowerShell must already be available
for daily setup; an unavailable prerequisite remains an explicit limitation.
No ordinary validation command invokes these provisioning routes implicitly.

The active toolchain authorities are `rust-toolchain.toml` for Rust,
`.node-version` for Node, and the repository root `package.json` `packageManager`
field for pnpm. GitHub workflows derive pnpm from that package manifest
instead of copying its version. Opaque controller tools compile the exact Node
pin from `scripts/controller-node-runtime.mts`; the two production attesters,
their complete workflow copy and the maintained held tool example keep exact
inputs because they have no checkout.
Renovate updates these representations with `.node-version` in the same Node
proposal. `scripts/dependency-automation.test.mts` rejects drift and checks
Renovate coverage for these and other nonstandard pins. Dated canary runtime
identities remain historical evidence. Changes to the current controller workflow
also require the reviewed workflow hashes in `scripts/release-capacity.mts` to be
refreshed; the changed resource-policy digest still requires separate initial
owner ratification and does not activate a release route.

The root `package.json`, `pnpm-workspace.yaml`, and `pnpm-lock.yaml` are the sole
JavaScript workspace and dependency-resolution authorities. Repository-wide
format, lint, and analysis tools are root development dependencies;
`apps/desktop/package.json` remains the product package and owns its runtime
dependencies, package-specific build/test tools, and scripts. The manifests have
disjoint dependency ownership. Install from the repository root with
`pnpm install --frozen-lockfile`. Root commands such as `pnpm
format:check`, `pnpm lint`, `pnpm build`, and `pnpm
test` forward to the desktop package without creating another lockfile.

For a manifest or lockfile change, preview the complete diff with
`just local-check --plan`. Run
`just test-node scripts/dependency-automation.test.mts` for early feedback on
the root and desktop dependency inventories and their shared dependency set.
Run the changed consumer's tests alongside it before publishing the candidate.

On Windows, run `./scripts/bootstrap-quality-tools.ps1`. It downloads the exact
Aqua release named by `.aqua-version` from Aqua's official release origin, verifies
the checked-in architecture-specific SHA-256, and provisions checksum-locked Ruff,
actionlint, and ShellCheck versions. Rust quality tools and PSScriptAnalyzer are
also resolved from repository pins. Verified payloads are reused below
`%LOCALAPPDATA%\Portcove\tool-cache`; each checkout receives only small ignored
shims in `work/tool-bin`. The bootstrap requires the `.node-version` runtime and
pinned pnpm to be active. It writes quality-tool shims only; Node and pnpm stay
with the active environment provider. Explicit setup retires recognized legacy
checkout Node/pnpm/Corepack shims and preserves unrelated files. Direct repository
Node children use the running Node executable, including when an old tool-state
file contains another path. Child processes retain the active environment's
provider ordering after the quality-tool shims, plus the Aqua and PowerShell
module paths. The bootstrap never changes the persistent user or machine `PATH`
or environment.

On Windows, Aqua-backed commands use the pinned cache executable directly after
checking the existing checkout state, archive receipt and reported version. A
stale machine `aqua.exe` cannot bypass the checkout's batch shim through native
process lookup. Missing or mismatched cached inputs fail with the bootstrap
repair command; commands do not install tools or change the persistent `PATH`.

Aqua integrity reads bounded YAML through the existing `yaml` parser, so comments,
quoting, key order and whitespace do not appoint tool authority. The semantic
allowlist still requires one standard registry, exact known package versions and
both checksum switches enabled. Duplicate keys, multiple documents, aliases,
unknown tags and additional authority fields are refused; publisher-digest and
checksum inventory verification remain separate and unchanged.

When an Aqua-managed package version changes in `aqua.yaml`, or `.aqua-version`
changes, run `just aqua-integrity-update` before validation. It first refreshes
the `.config/tool-bootstrap.json` Aqua version, asset ids, sizes and SHA-256
values from the publisher release for `.aqua-version`, refreshing only fields
already recorded, so it needs no previously installed matching Aqua. The
`--check` mode rejects a bootstrap identity that names another version. The
fixed-purpose updater then invokes
the pinned Aqua `update-checksum --prune` command against isolated staged copies,
requires the exact maintained Windows, Linux, Intel macOS and Apple-silicon macOS
asset inventory, and compares every generated package checksum with the matching
GitHub release asset's publisher digest before replacing `aqua-checksums.json`.
It preserves the pinned registry checksum exactly; a registry authority change
fails for separate review. `just aqua-integrity-check` is offline and rejects a
stale version, missing platform, unexpected asset, duplicate identity, or invalid
checksum before tool installation. These commands do not grant Renovate arbitrary
post-upgrade execution or replace Aqua's install-time checksum and attestation
verification.

Routine non-security development-tool proposals are eligible throughout the week
after the existing release-age check, within the six concurrent proposal slots.
Aqua and its managed Ruff, actionlint, and ShellCheck pins are proposed as one
qualification group. Renovate does not independently advance the standard
registry ref: if an actual tool update is unavailable in the pinned registry, or
a compatibility, integrity, or security repair requires a registry change,
advance that ref in the same reviewed change and run the integrity updater above.

### Pin authority and Renovate proposals

Each tool version has one canonical file that Renovate updates: `.node-version`,
`package.json` `packageManager`, `rust-toolchain.toml` and
`.github/quality-tools.json` (Rust quality tools and channel), `.aqua-version`,
`aqua.yaml` and the reviewed `taiki-e/install-action` digest in CI. Consumers
read those files rather than repeating versions. `node scripts/quality-tools.mts
--validate` rejects a repeated quality-tool version in a governed consumer,
including the cloud bootstrap.

Bundled release code that cannot read repository files at runtime keeps a static
copy only where `mirroredPins` in `scripts/quality-tools.mts` declares it. Each
mirror has a Renovate regex manager for the same dependency, so the copy changes
in the same proposal, and validation names any mirror that differs. Tests take
versions from the manifest or the mirrored constant instead of literals, so a
version-only proposal needs no test edits. Derived integrity data cannot come
from Renovate itself. The `Renovate derived data repair` workflow runs on
Renovate's own `aqua.yaml` or `.aqua-version` proposals. A read-only job refreshes
the Aqua identity (`aqua-integrity.mts --update-bootstrap`), installs that pinned
Aqua and regenerates `aqua-checksums.json` from publisher digests; because it runs
the newly pinned, unreviewed Aqua, it never receives a write credential. A
separate job runs no repository or Aqua code: it accepts exactly the two derived
JSON files and pushes them with a dedicated GitHub App token, only if the branch
still points at the regenerated head, so required CI runs on the repaired head.
It ignores other authors, re-runs by others and its own pushes, and Renovate
ignores its commit author (`gitIgnoredAuthors`). Until the App exists it changes nothing
and its summary names `just aqua-integrity-update`, which the aqua-group proposal
note also gives for manual repair.

To enable it, the owner creates a GitHub App installed only on this repository
with Contents read and write permission and no other permissions or events, saves
its app ID as the repository variable `PORTCOVE_RENOVATE_REPAIR_APP_ID` and a
private key as the secret `PORTCOVE_RENOVATE_REPAIR_APP_PRIVATE_KEY`. Branch
protection that restricts pushes to `renovate/*` must allow that App.

Linux and macOS retain `./scripts/bootstrap-quality-tools.sh`. Checkouts share an
Aqua root when `.aqua-version`, `aqua.yaml`, `aqua-checksums.json` and the Aqua
bootstrap data match. The versioned Aqua cache key excludes unrelated package,
Rust quality-tool and desktop-driver inputs; those still invalidate checkout
state and shims through the separate full pin fingerprint. Aqua retains its own
platform-specific package resolution and checksum and publisher-attestation
verification. The cache key identifies inputs; it is not proof of provenance.

The first bootstrap for a new Aqua cache identity requires a successful fully
verified install. Historical cache roots are not imported or adopted, and a
blocked first download or attestation fetch remains a prerequisite failure.
Checkout state must name the matching Aqua root; an old or missing root rejects
the state and directs Windows commands to bootstrap before probing an executable.
A failed download, checksum mismatch, unsupported architecture, partial extraction,
or invalid cached receipt fails closed. Previous verified payloads remain in place.
Run the bootstrap again to reuse Aqua's existing cache hits for matching inputs;
unrelated pin changes no longer select an empty Aqua root.

Run `just fmt-check` for the complete formatting contract, `just check-ui`
for UI build/tests, Oxlint, Fallow, and Stylelint, or `just script-lint` for
Python, shell, workflow, and PowerShell lint as a group. Individual formatter
and linter recipes scan maintained source without rerunning their tool-fixture
self-tests. The exhaustive `check-ui` and `script-lint` aggregates retain those
self-tests through one batched fixture invocation per group.

Use `just fallow` for explicit whole-Desktop qualification, `just fallow-tooling`
to investigate maintained repository JS/TS, `just fallow-review BASE` for a
meaningful branch review, or `just fallow-css` for substantial styling work.
The latter three routes are advisory. The review route uses the real merge-base
and complete relevant candidate diff, including dirty content, renames and
deletions; pass the intended target ref rather than assuming the previous commit.
Share an eligible retained candidate report with the independent reviewer, and
refresh it after relevant content, configuration, base or tool-version changes.
Ordinary fast CI and default focused local feedback remain free of exhaustive
Fallow work. [Fallow operations](reference/quality-operations.md#fallow-scopes-and-policy)
owns the enforcement mapping, evidence inspection and analysis limits.

## Validation tiers and resumable audits

[QUALITY](QUALITY.md#required-hosted-baseline) owns the required hosted baseline,
optional local feedback, qualification selection and receipt rules. This file
owns operation syntax and resource handling. [Development storage](DEVELOPMENT-STORAGE.md)
owns workspace, cache and cleanup operations.

Ordinary command selection and non-receipt execution live in
`scripts/ordinary-validation.mts`; hosted `ci-baseline.mts` consumes that module
directly. `local-validation.mts` owns optional local CLI/preflight and receipt
composition. `validation-evidence.mts` shares conservative inventory,
fingerprint and receipt primitives with the explicit audit; importing ordinary
hosted planning does not load audit or receipt orchestration.

Local receipt runs observe only runtime fields consumed by their selected reusable
domains. Repository-only receipts need Git/just identity and do not probe Cargo,
nextest, Aqua, PowerShell or pnpm. Non-reusable-only plans do not collect
receipt inventories/runtime. This changes prerequisites and setup work, not
selection or evidence admission: fingerprints retain every applicable field,
failed stages do not become successful, and explicit audit still inventories all
tools. Explicit transition/release audit routes and hosted provenance fields
remain supported; the consumed #1682 transition is not an ordinary prerequisite.

Use `just local-check --plan` to inspect optional complete-diff feedback,
`--preflight --json` to observe selected prerequisites, and `--fresh` to execute
without local receipts. Use `just audit --plan` for explicit audit selection;
`just audit --fresh` for a required fresh complete audit. Hosted selected routes
still require exact trusted authority/controller revisions; changed authority
cannot qualify itself. See [fixed hosted validation](#fixed-reviewed-hosted-validation)
only when that transport is needed.

### Choose where to run validation

Start with `just local-check --plan` from the current worktree. It prints the
selected checks and execution routes without running them. Use a focused
`just test-node`, `just test-ui` or `just test-rust` command when it answers the
current question. Guarded heavy local stages wait for capacity. While they wait,
other worktrees can keep editing or run lightweight checks. Use
`just resource-status --json` to inspect the queue.

For a cold build, a full suite or a platform check, prefer the existing PR CI
on the intended pushed commit. Use the Qualification workflow when the
[review and merge procedure](CONTRIBUTION-CONVENTIONS.md#review-and-merge)
calls for it. Keep the commit and run link with the result. Uncommitted changes
can use local feedback. If hosted CI is unavailable, keep using focused local
checks and leave required hosted checks pending.

Use `just desktop-verify` when the acceptance requires this machine, its
hardware or its desktop session. A cloud result establishes what ran there.
Local capacity, scratch placement and desktop exclusivity follow
[shared local resources](#shared-local-resources). Configure drive placement
in the [machine scratch profile](DEVELOPMENT-STORAGE.md#machine-scratch-profiles)
when needed. These repository commands work independently of agent hooks.
Avoid direct heavy commands that bypass admission.

### Warm single-session workflow

Pick up the owning specification once, implement with useful focused feedback,
then freeze a coherent commit for separate review and exact-head CI in parallel.
The [review and repair loop](QUALITY.md#review-and-repair-loop) owns the reviewer
packet, findings and repair;
[contribution conventions](CONTRIBUTION-CONVENTIONS.md#review-and-merge) owns merge; [pickup](PROJECT-GOVERNANCE.md#pickup-consumption-and-execution-upkeep)
owns requirement refresh and interrupted-work preservation. Do not add a routine
task-contract matrix or duplicate status narrative.

#### Resume and diagnosis decisions

For changed CLI command definitions or consent text, `just cli-help-check` runs
the existing help-contract regression through the Heavy Rust guard. For Playnite
protocol work, `just playnite-contract-check` builds/checks the C# output and runs
synthetic contracts; supplying both `-Cli <executable>` and `-Library <isolated-root>`
also checks the compiled producer/consumer boundary. It skips lifecycle fixtures
and packaging. `just playnite-check` retains complete fixture qualification and
packaging. These are optional early feedback; required hosted coverage is unchanged.

For retained native/consumer resources and current summaries, use the read-only
[handoff evidence checker](reference/handoff-evidence.md). It verifies references,
not execution ownership or acceptance authority.

Refresh material source/requirements changes and verify actual writers/resources
before overlapping work. Preserve failures and use the smallest discriminating
reproduction. An unchanged retry is not a repair. Historical operation evidence
is [conditional](reference/validation-operations-history.md).

#### Interactive app comparison

Open `scenarios.html?mode=interactive&journey=details` for the production detail
tabs with disposable managed, staged-update, backup-error, registered-external,
unknown-external and downloaded-setup states. Visit every section and resize with
an output-folder or launch-detail draft active. All actions remain simulated;
unsupported fixture operations are visibly refused and no original game files are
used. The existing preparation journey exercises retained work and completion.
The matched comparison journey keeps its shared identity and artwork fixture.

Native harnesses use `revealDetailSection` from
`desktop-review-controls.mts` before interacting with a section. It selects the
semantic tab and verifies the revealed panel; scrolling does not expose hidden
controls. Ordinary opening helpers stay neutral so initial-destination behavior
remains testable. Native scripts, browser renders, injected text enlargement and
native-host observations are distinct evidence scopes.

Native review click failures record the interaction stage and bounded original
error type, name and message before control geometry. Field limits include JSON
escapes and UTF-8 bytes so the original failure fits the existing log record.
An empty WebDriver message still has an error class. If collecting the control
context also fails, the diagnostic records that failure separately and preserves
the original cause.
These observations do not change visibility, enabled-state or pointer checks,
click dispatch, or the existing evidence limits.

The Linux selected setup journey explicitly converts CSS target coordinates into
WebKitGTK window coordinates at its measured 400% page zoom. The retained native
run rejected Element Click, and an unscaled viewport action opened Navigation
instead of Game files. DOM visibility, enabled-state and hit tests remain in CSS
pixels. Only this journey multiplies the final native point by page zoom, moves
the actual pointer, checks the target's native hover and CSS hit before pressing,
and sends one press/release without a fallback. Its report keeps both coordinate
spaces, scale and delivered-target result. Navigation, filters, review actions
and the restarted session use the same explicit policy. Default consumers and
Windows retain their previous dispatch. Settings heading, focus, dialog and native
picker checks still establish each transition; neither a successful command nor
these fixture checks establish Native acceptance by themselves.

Open `scenarios.html?mode=interactive&journey=collection` for a 12-entry mixed
collection or `journey=collection-large` for 60 entries. This mounts the actual
App with disposable in-memory transport; game/file actions are simulated and
unsupported actions visibly refuse. Expand the labeled demo review desk to change
journey, reset, or settle fixture preparation. It is not the real first-use state.

`journey=activity` adds two independent retained-setup records, including an
uncertain outcome. Starting preparation creates its own typed Activity record;
leaving, browsing another entry and returning preserves the original target.
Completion, failure and settled cancellation update that same record. Requesting
cancellation leaves it running until the review desk settles it. Fixture cleanup
changes only the selected disposable record. The demo's one pending preparation
is a fixture limitation, not product concurrency policy. Unsupported actions
still refuse; none of these records demonstrate Core execution or real files.

`journey=comparison` is a separate 12-entry scene shared by the comparison
authoring tool and the app transport. It includes duplicate ports, a long Unicode
identity, missing artwork and actual portrait/landscape/square PNG inputs. Run
`node apps/desktop/scripts/prepare-library-comparison.mts <absolute-reference-root> <new-absolute-output-directory>`
to create an isolated reference copy and viewer, with original reference and image
hashes plus the production revision/working-tree annotation. Existing output is
never overwritten, and changed reference entry points refuse generation. The
viewer expects the actual app dev server on 4182 and its reference server on 4184.
Use identical viewport, theme, view and scale; the independent realistic demos
remain separate. Diagnostic art does not change catalog mappings or user assets.

The app preview tracks the available viewport and retains the real workspace
scroll owner. For a labeled comparison frame, append `&embed=1`; this hides review
controls without changing application layout. Keep an explicit simulation label
in the parent and provide full-size links. Different populations or artwork in a
reference prototype must be labeled, never presented as a controlled A/B. Capture
matched production before/after views with the same fixtures, artwork, viewport,
theme and scale; a corrected reviewer wrapper can be shared by both conditions
when its difference from the original baseline is stated.

#### Static component scenarios

From the checkout root, run
`node scripts/dev-storage.mts run -- pnpm --dir apps/desktop dev`, then open
`http://127.0.0.1:1420/scenarios.html` in an ordinary browser. The development-only
page offers typed deterministic empty-library, ready-game, missing-source,
missing-tool, staged-update, interrupted-operation, refresh-failure and unavailable
artwork/provider previews. It also includes stable actual-component reference
compositions for a long-title Library, a narrow game-details workspace and a narrow
reviewed installation plan. Each reference renders one active workspace destination;
the installation review overlays the game-details destination. Each records its light/dark theme and
wide/narrow viewport in the rendered markup. Narrow references load the same page
inside a 36-rem iframe so the product's real viewport media queries run in a
genuinely narrow browsing context. It uses actual components and
generated transport types, with the existing test-fixture builders; it is not
another policy backend.

Select a reference in the page or open an exact handoff such as
`http://127.0.0.1:1420/scenarios.html?scenario=installation-review-reference`.
Selection updates the `scenario` query parameter, so an implementer can hand the
same stable ID, theme, size and typed state to a separate reviewer without
recreating fixture setup. The scenario ID identifies the supplied composition; it
does not identify native, packaged or human acceptance evidence.

Previews use React static rendering, not mounting or hydration. Their controls are
inert, callbacks refuse execution, and effects, subscriptions and native operations
do not run. The entry refuses production mode and a Tauri bridge before importing
the scenarios. Vite's production bundle gate rejects scenario modules, shared test
fixtures or the scenario HTML entrypoint. Every scenario names what is simulated.
The unavailable-provider case previews a failure notice, not image decoding; the
interrupted case previews supplied backup recovery state, not a crash. The preview
contains the detail-dialog scrim inline and disables its entrance animation; it
does not reproduce modal focus or overlay behavior.

Edit components/styles through normal Vite reloads and rerun focused tests. This
loop provides static layout/copy feedback without native compilation. It does not
qualify interactions, focus, controllers, IPC, platform or packages; use the native
harness for those obligations. #924's cache and feature-boundary migrations remain
separate work, not implied by these previews.

#### Real-browser component verification

After the frozen pnpm install, explicitly provision the pinned Playwright Chromium
headless shell on the checkout volume:

```powershell
node scripts/dev-storage.mts run -- pnpm --dir apps/desktop browser:bootstrap
node scripts/dev-storage.mts run -- pnpm --dir apps/desktop test:browser
```

`browser:bootstrap` installs only the reviewed Chromium shell and its companions
under `work/browser-cache`, then launches it to verify the result. A warm invocation
rechecks the same artifact. `test:browser` checks the existing binary and never
downloads one. It runs Vitest Browser Mode with a Chromium instance and the
selected bundle's scheduling and timeout defaults. Playwright traces stay in a per-run directory under
`work/bt` when a run fails. Failure screenshots share that invocation's namespace;
Vitest attachments may also remain in `apps/desktop/.vitest`. Both locations are
ignored by Git and retained for diagnosis. Repeated runs preserve earlier failure
files. Raw provider traces also remain after successful runs: reporter completion
precedes browser shutdown, and the pinned runner's close hook can run after a
shutdown failure. Reclaim these files only through an explicit owned-path cleanup
decision after confirming that their owning process has exited; the Cargo target
cleanup command does not manage browser traces.
In CI, the fast and full
frontend lanes run the explicit bootstrap before browser tests and upload failure
artifacts. The intentional failure probe is
`pnpm --dir apps/desktop test:browser:trace-probe`; it exits zero only after
verifying the expected assertion failure, completed shutdown and readable
diagnostics. Run it when validating diagnostic retention; its result remains
separate from product-test success.

The initial browser composition mounts the shipped adoption modal, its review
hook, shared controls, direction provider, styles, and a strict test-only Tauri
transport. Unexpected commands and argument shapes fail, and no real library,
filesystem, credentials, native picker, process, or mutation authority is present.
Node runs pure logic and SSR assertions. DOM components/hooks and the extracted
completion-focus predicate run in actual Chromium; a small separate project
enables forced colors. Standard React rendering/cleanup and renderHook serve
ordinary fixtures, while explicit roots preserve controlled lifetimes, remounts
and same-turn races. Neither jsdom nor its type package is installed.

The bounded accessibility matrix scans the complete Library in covers/rows, a narrow navigation modal, long-identity details and narrow engineering RTL language settings with all default axe rules. The narrow modal retains keyboard containment and return assertions; focused rule regressions elsewhere remain separate. Each scan retains an exact bounded JSON annotation under `.vitest/attachments/accessibility-audit` on success or failure, including rule IDs, incomplete findings, axe version and browser context. Existing always-run CI diagnostics upload these JSON files. An incomplete result requires explicit investigation; it never counts as an automatic pass.

The separate `browser-locale` project assigns only `locale-input.browser.test.tsx` to a real French/Auckland browser context. It checks fixed UTC history identity against local display, supported English fallback and the bounded RTL engineering preview, plus Control/Meta application input. Simulated platform labels and Chromium key dispatch do not establish native operating-system shortcut acceptance. Existing recovery navigation still uses the actual host's native end-of-document chord.

The static scenario page remains inert. Browser results are not native Tauri,
WebView, controller, operating-system, or package qualification.

## Agent model selection

[AGENTS](../AGENTS.md#delegation-review-and-escalation) names the delegation
responsibilities and [QUALITY](QUALITY.md#review-and-repair-loop) owns the review
loop. This section is the single place for concrete model recommendations.

### Current recommendations

Recommendations as of 2026-11-19. They are starting assignments by
responsibility, not claims of equivalent performance or compute across
providers. The two visual-helper choices in particular are separate starting
points, each to be evaluated on its own evidence. The implementation owner is
normally the main session itself, which runs on the model the person selected;
these instructions do not change it.

| Responsibility                                 | Codex                   | Claude                      |
| ---------------------------------------------- | ----------------------- | --------------------------- |
| Delegated implementation (only when asked)     | `gpt-6.2-sol`, medium   | `claude-sonnet-5-5`, medium |
| Independent reviewer                           | `gpt-6.2-sol`, medium   | `claude-sonnet-5-5`, medium |
| Critical reviewer (listed critical areas only) | `gpt-6.2-astra`, high   | `claude-fable-5-2`, high    |
| Specialist (named difficult problem)           | `gpt-6.2-astra`, high   | `claude-fable-5-2`, high    |
| Research scout (bounded extraction)            | `gpt-6-luna`, medium    | `claude-haiku-5-5`, medium  |
| Visual helper (optional)                       | `gpt-6.1-terra`, medium | `claude-sonnet-5-5`, medium |

Escalate an independent review to `claude-opus-5-5` or `gpt-6.2-sol` at high
effort only when a first review leaves a substantive unresolved question that a
stronger pass is likely to settle. The critical reviewer and specialist rows are
for the narrow cases QUALITY and AGENTS name, not for routine PRs.

The [OpenAI model catalog](https://developers.openai.com/api/docs/models)
lists GPT-6.2 Sol and GPT-6.2 Astra with both `medium` and `high` reasoning.
The local Codex model cache included both model IDs when checked on 2026-11-19.
The other model recommendations were checked against the official OpenAI and
[Claude model catalogs](https://platform.claude.com/docs/en/about-claude/models/overview)
on 2026-11-13.

The local Codex CLI
0.164.0 model list cached on 2026-10-25 offered `gpt-6.1-sol`, `gpt-6-astra` and
`gpt-6-luna` but not `gpt-6.1-terra`; Claude Code 2.1.323 accepted and ran a
delegated research scout requested as `haiku` at `medium` effort, without
separately reporting the served model. When the client does not
offer a listed model, use the closest model it offers in the same provider's
tier for that responsibility and record the substitution.

Default to the provider and environment selected for the session. Request each
delegated assignment's model and effort through the client's native delegation
where it supports them: Claude Code's Agent tool takes a model family alias
(`opus`, `fable`, `sonnet`, `haiku`) and an `effort`; this table is the
repository instruction that asks for that effort. When a client cannot select a
model or effort for a subagent, the subagent runs on what it inherits; say so
rather than claiming the recommended setting. Delegate only when the assignment
is bounded and worth the coordination cost. Updated defaults apply to new
assignments; ongoing work keeps its models unless the owner deliberately
escalates or must transition.

### Usage controls

Delegated agents are short-lived. Each assignment states its end condition: a
report, findings, or a pushed draft candidate. It never sleeps, polls or watches
CI, review or merge. Prompt caches expire after short idle periods (five minutes by default for
Claude), so a waiting agent rewrites its whole context each time it resumes;
that was the main source of the cache-write increase after the 2026-11-13
recommendations. Only the main session waits, once, for all of its candidates. Resume a
reviewer for a repair delta only when it ended recently; otherwise give a fresh
reviewer the delta packet. Parallel delegated implementation needs an
explicit request from the person who assigned the work, not from a parent agent, because each delegated owner repeats the whole
repository orientation.

### What instructions control

Repository Markdown guides model choice, delegation, review behavior, escalation
and completion. It does not change the model of the already-running main session,
create account access or spending authority, or enforce a filesystem sandbox. A
documented model, effort or permission has taken effect only when the client
reports it.

A reviewer told not to write is _instructed_ non-writing. A _technically
restricted_ reviewer lacks write tools or runs in a read-only sandbox. Claude
Code's read-only agent types (for example `Explore`) omit edit and write tools
but keep a shell and may keep write-capable MCP tools, so they are restricted
from editing tools, not sandboxed. The built-in `Explore` and `Plan` agents also start without project instructions,
so give them the packet in full. Codex documentation describes subagents as
inheriting the parent session's sandbox, with no separate read-only reviewer
sandbox; a Codex reviewer in a writable session is therefore instructed
non-writing only. This was not observed here. Portcove's review policy
requires a non-writing reviewer, not a particular enforcement mechanism: prefer a
restricted agent type where one exists, and in every case confirm the reviewed
head and `git status` are unchanged after review.

No native agent configuration is checked in. Both clients load `AGENTS.md`.
Claude Code's delegation was observed accepting a model alias, an effort and a
read-only agent type. Codex documents per-spawn model and effort but no
read-only reviewer sandbox, and neither was observed here; the post-review
`git status` check covers that gap without new configuration. Claude Code reads
`AGENTS.md` only when no `CLAUDE.md` applies: a `CLAUDE.md`, `.claude/CLAUDE.md`,
personal `CLAUDE.local.md` or ancestor-directory `CLAUDE.md` suppresses it, as do
instruction settings that select only `CLAUDE.md`. A Portcove `CLAUDE.md` or
`CLAUDE.local.md` must import `@AGENTS.md` rather than copy the contract; check
that an ancestor-directory file does not displace it. Add native configuration only for a demonstrated gap that
Markdown cannot close, and record that gap with the change.

### Keeping recommendations current

During existing maintenance, not per issue, check official model releases,
retirements and client capabilities. When a newer model may improve a
responsibility, try it on a few representative Portcove tasks: a clean change and
a known-defect example for reviewers, a bounded question for research. Compare
correctness, missed substantive findings, false blockers, repair effort, time and
actual usage where available. When the evidence supports a change, update the
table, its date and the availability note in one commit whose message gives the
rationale; version history retains the previous recommendation. No benchmark
platform, scheduler or registry is maintained.

## Skills

Repository-local skills under `.agents/skills` progressively load task-specific
execution detail. Each skill resolves the active checkout root before using
paths. General architecture, authority, review, and safety obligations remain in
`AGENTS.md`; skills do not become a parallel implementation or planning authority.

| Skill                           | Load for                                                                   | Do not load merely for                                                                          |
| ------------------------------- | -------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `portcove-desktop-verification` | Native Desktop interaction or presentation qualification                   | A routine noninteractive UI unit-test edit                                                      |
| `portcove-port-qualification`   | New-port investigation, catalog admission, or lifecycle requalification    | Ordinary product UI work; add `portcove-roadmap` when intake or live Project fields also change |
| `portcove-release-validation`   | Release, package, updater, signing, or protected release-policy validation | Permission to publish, sign, change keys, or widen authority                                    |
| `portcove-roadmap`              | Issue intake, dependency, live Project, or readiness reconciliation        | Product implementation without planning mutations                                               |
| `portcove-daily-discovery`      | Daily incremental native-port research and neutral canonical intake        | Port implementation, catalog admission, release planning or gameplay qualification              |

The daily discovery runner's `plan`, foreground `run` and read-only `status`
commands are documented in [daily investigation](DAILY-PORT-DISCOVERY.md#maintained-runner).
Codex starts `run` with `tty:true` and keeps its returned session open through
explicit `finish`; a noninteractive launch is refused before Git or API work.
The runner retains provider-capacity probes and performs at most one semantic
inventory reconciliation while preserving the original failure and retry limits.

Claude Code discovers skills under `.claude/skills`. Each entry there mirrors one
canonical skill's name and description and only routes to its `.agents/skills`
file; `scripts/repository-skills.test.mts` requires the two sets to match. Change
the canonical skill, then copy any changed trigger text to its pointer.

The reusable Windows diagnostics skill is installed in the user's Codex skill
directory and can be used outside Portcove. Keep a repository skill focused:
update its trigger and owning references when behavior changes instead of copying
the same detailed contract into the root instructions.

## Finite acceptance packets

The existing Windows/Linux verification route accepts optional
`--acceptance-bindings-file ABSOLUTE_JSON` for an owning finite qualification.
The same declarations can be supplied in retained, explicitly non-secret
`runner-metadata.json` through the documented low-level route. They name the
actual author/source review, requirements with required scenarios, acceptance
criteria with required image filenames, reusable evidence and visible gaps.
These are execution declarations, not a new universal packet gate.

The harness retains declared inputs before launch. After initial isolated
application readiness and before selected scenarios, it writes
`preflight.json` outside the source checkout, alongside the retained prelaunch
observation. It freezes source/current-target/composed-tree, partial build-input
fingerprint, product artifact identities, declared harness inputs, runtime,
initial fixture identities/state, requirements and scenarios. Runtime bindings
include observed browser/OS/Node versions and the retained public private-X11
receipt where applicable; authentication bytes remain excluded. Original fixture
reads remain protected by the existing cooperative ownership and content checks;
retaining fixture copies does not prove immutable Core consumption. It needs no future
screenshots. The build inventory's incomplete external native SDK coverage
continues to require the normal Cargo build in the build-oriented
`desktop-verify` route; it is not a native cache waiver. The explicit built-product
`desktop-test` route may rerun a changed harness against an existing executable
after review establishes unchanged effective product inputs. Preserve that
product's actual compilation/Cargo-validation revisions and platform-specific
frontend/build provenance, record the new harness head separately, and keep
native SDK completeness and automatic native reuse false. This does not require
restoring another platform's working `dist` or relabeling an older binary as a new build.

After the run, `evidence.json` remains the actual run observation. The existing
`completeAcceptancePacket` helper writes the same format at stage `completed`
only after the canonical run binds the exact preflight and its observed build,
product, harness and execution dependencies, real outcomes, retained artifacts, process-closure evidence,
image-specific inspection, separate outcome review and final delivery bindings
are supplied. Never insert placeholders or treat report reading as image
inspection. Inspect each required PNG itself, rehash it and record reviewer,
time and findings against those exact bytes. Required visuals also bind to their
successful settled capture receipts and their criterion's declared scenario.
Closure uses the existing Windows process inventory/exit receipt or Linux
positive PID-1 namespace join; an arbitrary artifact and caller flag are insufficient.
Missing images, failed mandatory setup, required gaps, failed,
skipped or unsupported outcomes cannot become qualification success. Preserve
failed evidence and the original preflight; a packet does not confer acceptance,
merge authority or permission to change its own verifier.

`reusableAcceptanceScenarios` compares effective product, harness, runtime,
fixture, state, requirements and criteria bindings. Product changes invalidate
product-dependent observations; harness changes invalidate scenarios using those
inputs; runtime/display/fixture/criteria changes invalidate their observations.
The bounded profiles conservatively rerun the selected affected set when a
shared binding changes. Missing/ambiguous bindings require requalification.
Documentation-only source changes may retain fully bound evidence while exact
source-head CI remains required. Reuse references a previous completed packet
and the unchanged evidence bytes, preserving its original execution source and
time. Historical version-2 acceptance is not retroactively subjected to this
format or granted earlier custody by a later copy.

Keep the existing fresh current-target/composed-tree review and trusted guarded
delivery route. A changed target requires an explicit reviewed qualification
decision; candidate declarations cannot waive required acceptance or protected
pre-change qualification. Retain one existing exact-head watcher and compact
change-driven progress. At finite completion, summarize already-observed build
reuse, deduplicated bytes, affected reruns and removed duplicate steps without
creating a benchmark or numerical gate.

## Bounded native readiness and private Linux execution

`captureSettledVisual` requires a scenario, intended target and caller-specific
semantic readiness. The connected-folder completion journey uses it for each
required image. Within the same deadline, two consecutive semantic/viewport/target
observations must match before its single candidate screenshot. This waits for
layout transitions; a later change still fails capture. It records state before
and after PNG capture, retains and hashes the exact image, then publishes the
capture receipt. Loading, offscreen targets, changed state, timeouts and retention
failures produce diagnostic evidence; they cannot publish an accepted capture.
Other legacy diagnostic screenshots retain their existing scope.

The test-only `apps/desktop/test/capture-target.ts` preflight is shared by the
browser adapter and selected native keyboard captures. Callers identify a single
target, scroll it into view, and require two unchanged observations within a finite
budget. Visual capture accepts decorative `aria-hidden` content while refusing
hidden/transparent ancestors, ancestor overflow clipping, zero area and targets
outside the viewport. Semantic readiness retains its own checks. Oversized panels
cannot supply a complete-panel image: capture identified title/actions instead.
Vitest annotations retain bounded JSON geometry/outcome attachments for successful
and refused browser captures. Ordinary hosted browser diagnostics retain annotation
JSON and the selected capture PNGs for seven days on success and failure through
the existing artifact upload. Native adapters retain successful geometry through
`captureSettledVisual` and refused preflight observations in bounded failure
receipts, preserving the original failure and existing receipt. Actual pixel inspection and journey assertions remain
separate obligations. These helpers are excluded from production imports.

Controller capability receipts distinguish API absence, access failure/restriction,
no exposed device and exposed-device inventory. The exact opt-in
`native-controller-api-fallback` declares absence/restriction as fallback coverage.
It cannot satisfy controller functionality. `native-controller-large-list` still
requires actual injected behavior and an available API; no physical-controller
qualification is added. Device exposure alone is not a physical observation.

The standalone Linux `native-linux-webview-origin-boundary` scenario explicitly
selects `native-compatibility-qualification`; it is excluded from ordinary profiles.
Use the existing native harness and private-X11 route below with that feature build,
without a capability overlay. An owned loopback page is created before launch;
the embedded qualification driver uses the separately checked harness port plus
two. Actual Tauri metadata identifies WebKit handles. Secondary, remote and
same-label remote-main requests must reach their expected IPC guards, followed
by a healthy local-main return with the same library identity and generation.
This fixture establishes no ordinary-package, media-device, updater or minimum
environment claim. Its listener stays owned until native cleanup joins.

`node scripts/desktop-linux-x11.mts --config ABSOLUTE_JSON` reuses the
ext4/private authenticated virtual-X11 route. On Windows it holds the existing
Windows native slot and Heavy Rust guard while dispatching existing Ubuntu tools;
Linux holds its own native slot and maintained PID namespace/init controls.
Stages `gtk` and `harness` permit selected diagnostics without running a whole
journey. A version-1 configuration declares existing absolute `xvfb`, `xkbcomp`,
`output_root` and `harness_args`; Windows dispatch additionally requires existing
absolute Linux `node` and `tool_cache` paths. It installs nothing.

The parent binds its actual ordinary caller UID to the bootstrap namespace map;
public configuration cannot supply that binding. The inner application UID/map
remains 1000-to-0. A different host UID needs its own actual runtime observation.
For example:

```json
{
  "format_version": 1,
  "stage": "gtk",
  "xvfb": "/existing/Xvfb",
  "xkbcomp": "/existing/xkbcomp",
  "output_root": "/owned/ext4/evidence",
  "harness_args": [],
  "node": "/existing/node",
  "tool_cache": "/existing/tool-cache"
}
```

Use `stage: "harness"` with the existing `desktop-test` arguments for the selected
scenario. Keep outputs fresh and isolated. Runtime receipts exclude the private
X11 cookie and its file identity. Positive current namespace joins are required;
unknown closure retains guards instead of reclaiming another process. The route
preserves GTK chooser ownership checks. It establishes only actual GTK/WebKit on
that private virtual display; WSLg, physical display/controller and other Linux
routes remain separate. Missing or unsupported prerequisites are reported; no
provisioning or fallback qualification is implied.

The standalone Linux `native-library-recovery-bundle` uses a fresh real
GNOME Keyring in the same private D-Bus session as the harness and application.
The wrapper records the unlocked default collection before running the
library-recovery flow. It keeps the store and its generated password private
and uses the pinned harness Node executable with Bash, GNOME Keyring and
gdbus. The public hosted `linux-library-recovery` operation uses Ubuntu 24.04
with WebKitGTK 2.52.6 or later. It uses the same disposable interpreter profile,
namespace preflight and quiescent withdrawal as the Linux package-boundary
operation. It retains those receipts, keyring readiness, recovery observations,
process exits and images. The keyring files stay in the private session.

For a published Windows package, dispatch **Native design compatibility** with
`runner=windows-2022` and an exact immutable Preview `recovery_preview_tag`.
Select `operation=windows-installed-library-recovery` for the restore and
activation journey or `operation=windows-installed-library-organization` for
Favorite and collection persistence with the owned Jak fixture. The disposable
hosted runner refuses an existing Portcove registration. It verifies the release attestation
against the annotated tag, installer, CLI and checksum manifest before the
normal per-user NSIS install. The selected scenario runs while that registration
is present. The runner verifies the installed executable and registration
again after the scenario restarts the app. It retains the package and
registration identities, native reports and
screenshots in bounded job logs. Decode the retained evidence with
`node scripts/native-backup-evidence.mts recover LOG OUTPUT`. The disposable
runner owns the installation lifecycle.

An ordinary Linux appearance restart retains its captured driver until the
existing stop action and that exact child's exit have completed. A failed join
keeps the reference for owned cleanup and refuses the replacement launch. The
private namespace still owns final descendant closure; a driver exit alone does
not establish whole-tree quiescence. Selected Linux sessions keep their existing
namespace stop/join authority and its retirement budget.

For ordinary Linux shipping boundaries, select only
`native-linux-packaged-webview-boundary` and pass `--package-evidence ABSOLUTE_JSON`.
The maintained private-X11 route also requires an installed Google Chrome at
`/usr/bin/google-chrome`. It creates a desktop association and explicit fresh
browser profile inside its owned XDG directories, retains browser/opener identities,
and observes the approved destination through the real browser's profile-bound
DevTools endpoint. Chrome keeps its normal sandbox. This observation covers that
isolated association; the host's ordinary default-browser configuration remains
separate. Existing personal browser profiles are not selected. The owned profile
also retains a default-redaction network log with a 4 MB size budget and ten-second
capture for failed-navigation diagnosis; it is not destination acceptance.
The manifest binds the current source, exact ordinary
`pnpm --dir apps/desktop desktop:build --bundles deb` command, empty qualification features,
package and configuration identities, and the actual `dpkg-deb --extract` receipt
with its `usr/bin/portcove-desktop` identity. This route uses the existing native
PID namespace and requires positive join before releasing custody. It observes
the extracted DEB payload; it supplies no system installation, updater or
claimed-minimum evidence. Windows current-installed NSIS acceptance keeps its
separate existing route.

Only this standalone Linux packaged case uses WebKit's nonautomation `WebPage`
inspector transport. WebKitGTK 2.50.4's automation session can grant media before
the application's normal permission callback, so a WebDriver media result cannot
qualify that refusal. The maintained native namespace launches the ordinary
executable directly with a loopback-only `WEBKIT_INSPECTOR_HTTP_SERVER` child
environment; `TAURI_WEBVIEW_AUTOMATION` and the legacy inspector variable are
absent. No production feature, CSP or permission override is added. Other native
scenarios keep their existing driver routes.

For ordinary Linux development continuity, run exact standalone
`native-preparation-cancellation` and `native-linux-interrupted-preparation`
selections with the normal WebDriver transport. Both use the maintained private
PID namespace and positive namespace join. The cancellation selection retains
the existing renderer reload, same Core operation identity and actual UI cancel
observations. The interruption selection requires a live owned preparation,
invalidates its WebDriver session without deleting it, closes the namespace
init's private control pipe and waits for successful join before fresh startup
against the same owned library. It records the retained activity, workspace,
doctor repair item, cleanup preview and hashes of the owned source, runtime and
save. It never writes a product process-quiescence flag: uncertain Core proof
must still refuse cleanup with manual review. This is forced namespace teardown,
not an application-only kill, graceful close, OS shutdown, installed package or
minimum Linux environment claim. No qualification feature is required.

The existing manual `Native design compatibility` workflow also offers the fixed
`linux-preparation-continuity` operation on the standard `ubuntu-22.04` runner in
this public repository. It builds ordinary app/CLI artifacts in a fresh target,
compiles the owned probe, and runs both exact scenarios sequentially through the
same private-X11 adapter. Its private input store is outside the checkout under
the runner's temporary directory. Failed observations, exact report/image bytes
and their original-name/hash inventory use the existing bounded job-log codec;
there are no artifact uploads or caches. Collection excludes private profiles,
display cookies, retained executables and complete input payloads. Source and
binary identities remain recorded in the actual build and native reports.
Its hosted result remains distinct from local Windows/WSL or minimum-OS proof.

Before executing the unchanged boundary assertions, the observer requires the
listener's live PID/generation, executable digest and owned namespace ancestry,
one advertised page target, the actual local main document and
`navigator.webdriver === false`. WebKit `Runtime.awaitPromise` preserves the
ten-second script deadline and callback failure; expired replies cannot satisfy
a later operation. The final listener recheck and ordinary native namespace join
remain distinct evidence. Inspector discovery or evaluation failure is a failed
prerequisite, never a permission refusal or a package pass.

The existing manual `native-design-compatibility.yml` workflow also offers the
fixed `linux-package-boundary` operation on standard `ubuntu-22.04` only. After
review and ordinary candidate CI, it prepares the distribution's matching
`linux-modules-extra` Vivid capture-only webcam and a foreground private PulseAudio
null source. The [Linux 6.8 driver contract](https://www.kernel.org/doc/html/v6.8/admin-guide/media/vivid.html#configuring-the-driver)
defines the single webcam node; its supported 640×360 format replaces the failed
DKMS loopback fixture. The outer mapped-user probe is preparation evidence.
The fixed internal media launcher repeats the bounded positive reads inside the
application's final user/mount/PID namespace immediately before spawning the
ordinary executable, with no intervening namespace or credential change. Its
readiness receipt records namespace links, UID/GID maps, credentials and
device/socket identities for the wrapper and app. Application start ticks,
namespace IDs and executable hash must also match the live inspector listener
before any application assertion. Missing or mismatched readiness fails
admission. The existing namespace init owns both descendants; final join evidence
does not imply normal application or wrapper exit.
Existing devices, missing matching modules, module/signature refusal or unknown
process joins stop qualification; no custom kernel, reboot, key enrollment or WebKit
permission override is used. Only the operation's identified quiescent fixture
may be removed. This route supplies no physical capture, installed GUI or minimum
claim, and a ready fixture alone does not satisfy the strict media refusal.

## Native desktop smoke tests

Run `just desktop-verify --scenario native-library-recovery-bundle --require-clean`
on Windows or Linux x86-64 to check verified bundle creation, inspection, restore
and explicit activation in isolated libraries. On Linux, use a graphical session
with the production credential store available and the owned GTK folder-picker
prerequisites. The scenario also checks source changes after
creation review, overlapping destinations, and a tampered copy. It records the
verified receipt, saves, installation and backup identities, and the selected
library across restart.

Select `native-library-recovery-interruption` for the instrumented Windows
process-loss check. It stops the owned app after creation has copied files and
again when restore has recorded its import journal. Resume uses the original
staging folder or restore destination. The test checks that no unpublished
bundle verifies, source data stays intact, and the original library stays open.

For the normal Codex and maintainer workflow, start with a non-launching plan and
then run the smallest useful selection:

```powershell
just desktop-verify --list-scenarios
just desktop-verify --scenario keyboard-layout --plan
just desktop-verify --plan
just desktop-verify --scenario keyboard-layout
just desktop-verify --scenario native-design-system-compatibility
just desktop-verify --scenario keyboard-layout --scenario accessibility
just desktop-verify --profile presentation
```

`keyboard-layout` reads back the native window and WebView viewport after its
narrow-size request. A native minimum-width clamp keeps the desktop navigation
journey active; it does not establish compact drawer coverage. The retained
`keyboard-layout-navigation.json` records the actual dimensions and explicitly
marks compact navigation unexercised outside its breakpoint. Where the actual
viewport is compact, drawer visibility and both navigation landmarks remain
required. Browser compact-navigation coverage and `native-interface-size` cover
their own responsive and enlargement contracts separately.
Native fixture text replacement uses explicit WebDriver select-all actions and
modifier release before separate Backspace and plain-text commands. This keeps
real keyboard editing coverage on WebKitGTK drivers that retain the modifier
across a NULL within one Element Send Keys command; it does not set DOM values.

`native-interface-size` selects presets through the actual Appearance control.
Before sending its selection keys, it waits for the popup to own focus and
checks the highlighted option before committing. A mounted listbox alone does
not establish keyboard readiness. Failures retain viewport/preference observations
and a screenshot before reset/resize cleanup; the original assertion still fails.

`native-secondary-panel-presentation` uses a fresh Windows fixture library and
an owned prepared installation. It inspects DAT editing, metadata export,
ready notices, mod original-file choice, recipe/provider reviews, retirement,
file preservation and portable-save feedback in both themes. The supplied
provider fixture exercises keyboard Add with an incomplete file list and with
one eligible file in a complete list. The first opens the chooser. The second
queues immediately. Both wait for Check files before requesting the exact file
plan. The retained
observation identifies supplied replies and controlled refusals. DAT and the
successful metadata export use actual isolated Core operations. Ordinary
owned preferences and background setup requests retain their existing paths.
Its fixed projections remain in the renderer cache until the disposable session
closes, so this selector runs alone. Existing owned-session cleanup and exact
input receipts apply.

`native-library-layout` uses two owned inert installations to check both Library
views and themes through ordinary window sizes and native interface sizing. At
startup it imports the existing red/blue diagnostic JPEGs into the disposable
Library and waits for their loaded images, isolating resize behavior from
catalog-network arrival and failure notices. These are geometry fixtures, not
game-artwork references. At
200%, it retains settled screenshots and an ordinary/wider/compact/ordinary
resize cycle with the exact overflow trigger focused. Observations distinguish
requested outer size, actual outer size, effective viewport and scroll-owner
geometry. Query, view, entry count and trigger focus must survive the cycle;
the existing 300%/400% reflow and detail-return checks still apply. This is a
bounded native fixture check. It also inserts an explicitly recorded DOM-only
artwork-feedback notice while the menu is open, checks menu focus/scroll, then
inserts feedback again after returning to the exact trigger. It checks visible
focus before and through resizing. This layout
perturbation does not establish a Core artwork failure or provider behavior.
The notice is removed after capture; imported artwork and selections remain
unchanged. It is not
large-collection, gameplay, OS DPI, physical
controller or assistive-technology acceptance.

`native-collection-artwork-presentation` is a standalone Windows opt-in with a
ten-minute harness budget and the existing identity-bound native review cleanup.
It uses the normal app and a fresh source-free library. The actual accepted
catalog supplies the two-member `andreyvelsk-com-mobilerpgpack-phone` and four-member
`crownpark-xbox360-native-ports-collection` listings, member credits and digests.
Public thumbnail IPC is bound to the actual library generation and artwork choice
revision; retained PNG identities are compared with displayed images. Discover,
detail and credits use settled, contained captures in both themes at the supported
960×640 outer window. A four-member compact representative uses that same window
at 200% through the production Ctrl+0/Ctrl++ native WebView sizing route. Records
bind the actual outer size, saved percentage, device pixel ratio and effective
viewport; the compact viewport must be half its measured 100% baseline, within
two CSS pixels. Full credits are captured at 100%; the compact capture frames
their opener while still checking every source link and credit. Back must restore
the exact Discover opener focus. Theme/interface-size preference changes use
existing controls in the isolated profile and are restored. Catalog and artwork
choices remain unchanged; no original files, runtime installation, catalog
replacement or provider credentials are used. Restoration completes before the
final report is serialized, including any restoration failure.
Public failures retain concrete member failures and any partial/fallback evidence
and fail complete-collection acceptance. Browser fixtures for Library/Manage remain
separate evidence; this listing-only native case does not qualify those installed
surfaces, gameplay or publication. It is absent from routine profiles.

The collection case collects bounded diagnostic observations before checking its
unchanged-catalog invariant and retains them in a sidecar during finalization.
It records document and indexed entry hashes, the
existing catalog and listing delivery status, and early command/request IDs from
the private host logs. Object-key-normalized hashes are diagnostic transport
identities, not Core definition or trust identities; array order remains meaningful.
The sidecar is limited to 2 MiB within the unchanged 12 MiB evidence codec. Host
logging is best effort: missing, changing, malformed or excessive logs are recorded
as incomplete, never as proof that a command did not run. These observations do not
reset the initial catalog digest or weaken source, status, artwork-choice or cleanup
assertions.

`just desktop-verify --scenario native-saved-folder-hash-resume --require-clean`
selects one standalone
Windows journey outside routine profiles. An isolated first-party CLI seeds a
saved root and a hash-limited batch of two inert inputs. Desktop continues the
same bounded scan, preserves the earlier match, freshly reviews the newly found
input, and cancels without registration, acquisition or original-file changes.
The receipt binds the actual executables, source, screenshots and positive
owned-process closure. This case does not establish native picker, setup
execution, gameplay, physical storage or Linux acceptance.

`just desktop-verify --scenario native-reviewed-discovery-setup-batch --require-clean`
selects one standalone Windows journey. The CLI first seeds an isolated saved
folder and two inert source registrations. Desktop scans the folder and lets the
operator select two compatible integrations. The scenario cancels one batch
review before selecting both games again and confirming their installation.
Both portable-package fixtures share the admitted game source. The other source
registration remains an unchanged custody control; this case does not execute
the separate PS1 preparation fixture.
It checks the installed files and retained installation identities after an
application restart. Original files, source registrations and saved folders stay
intact. Launch history stays empty. Reports include screenshots and positive
owned-process closure. This fixture does not establish native picker, real-game,
gameplay or physical-storage acceptance.

`just desktop-verify --scenario native-standing-setup-source-return --require-clean`
selects one standalone Windows journey. The CLI seeds an isolated saved folder
and inert originals before their owned directory becomes unavailable. Desktop
saves one Set up when ready choice. An observer records the actual automatic
pass without changing its request or response. The pass must name the missing
saved folder and leave attempts, batches and downloads unchanged.
After positive process exit, the restart owner restores the same directory.
Normal startup then installs only the selected integration. The scenario checks
the files, consent and retained identities after another restart. No game starts.
This fixture does not establish SMB reconnect, physical storage, real-game or
gameplay acceptance. A failed run retains the unavailable original directory
rather than restoring it while the consented app is still live.

`just desktop-verify --scenario native-game-settings-review --require-clean`
selects one standalone Windows journey outside routine profiles and hosted
product groups. Run it as explicit acceptance from an interactive,
non-elevated (medium-integrity) Windows desktop session. Hosted runners present
a high-integrity token. Core refuses settings editing there by design, so a
hosted run can only reproduce that refusal (run 44933173974). The owned install
fixture declares two inert settings files. Desktop drafts edits to both files,
retains them through navigation, then saves only the reviewed audio file through
native IPC. An outside edit makes the next audio review stale. Core refuses it,
and both outside copies stay byte-identical. Desktop saves the display file
independently while retaining the held audio draft. The receipt records verified
file bytes after comparing canonical and runtime copies. The executable is
inert and no game starts.

`just desktop-verify --scenario native-large-discovery-setup-review --require-clean`
selects one standalone Windows or Linux review journey outside routine profiles.
The private-X11 wrapper derives both waits from the selected harness budget:
this case retains its ten-minute deadline, an eleven-minute harness wait, and
an eleven-minute-thirty-second launcher wait for failure capture and positive joins.
An isolated CLI saves one root and registers 21 distinct inert originals, with
25 identical copies of each original. Desktop continues the bounded scan to
525 retained matches, exceeding the 512-match Core preview, then selects all
20 independent eligible games before loading
the remaining result page, and leaves one game's two implementations unselected.
Keyboard activation opens the exact twenty-game review and cancels it. No batch,
download, installation or launch may occur; original files and registrations stay
unchanged. The native receipt includes the scan identity, selected plans, counts,
screenshots and ordinary harness process cleanup. It does not establish native
picker, retail, gameplay or physical-storage acceptance. Execution of a reviewed
batch is qualified separately.

`just desktop-verify --scenario native-selected-setup-completion --require-clean`
selects the standalone owned-input journey on Windows: bounded two-port
review, actual individual installation cancellation/retry and inert preparation,
return context, complete game/BIOS review and saved-input restart. On Linux, the
existing low-level `just desktop-test` route selects the same scenario with
explicit compiled app, CLI, owned probe and verified Tauri/WebKit drivers in a
new isolated output directory. Bind the clean source and actual runtime/build
identities before that launch; a failed legacy desktop doctor remains failed.
The GTK/WebKit route requires the existing desktop SDK/drivers and permitted private
user/PID/mount namespaces. Each driver launch has an owned PID1 control wrapper;
private EOF stops that init, and a launch-bound Ready identity plus a normal
`unshare` join proves descendant closure before restart. Signaled or unknown
joins retain the fixture and the owning native slot for custody resolution;
they never qualify through procfs disappearance or a numeric host-PID kill.
Runtime/helper identities and failed evidence remain in the receipt directory.
This is scoped native fixture acceptance, without gameplay, physical-storage or
shipping-package claims. The separate saved-folder selected-review scenario is
also available on these two platforms.

`just desktop-verify --scenario native-preliminary-selected-setup --require-clean`
selects an isolated Windows journey for the missing NotRun continuation. The
fixture uses the maintained pinned-validator selection contract with an owned
inert release. Real Core discovery and deliberate current-location registration
make the preliminary input eligible for bounded setup selection. The journey
checks the warning, fresh Core setup review, neutral cancellation and return
with selection preserved. No validator, preparation, acquisition, gameplay,
physical-storage or Linux execution is claimed. The existing preliminary
review-only scenario remains separately selectable.

### Select a native scenario and profile

With no selector, `desktop-verify` uses the `smoke` profile. Exact `--scenario`
flags are repeatable and mutually exclusive with `--profile`; selection is normalized
in catalog order. The pure `scripts/desktop-execution-plan.mts` supplies fixture
requirements, build features, initial receipt sources and ordered family entries.
The harness consumes that order after workspace refresh/history and before reload;
its existing scenario attempt remains responsible for dependency gating and
selected/setup attribution. Preparation retains its nested traversal and browser
reassignment. The coordinator obtains the current browser at each family call.
Use `--list-scenarios`
to see stable IDs, descriptions, profile membership, prerequisites and host-impact
metadata. `--plan --json` and `--list-scenarios --json` provide machine-readable
output without building or launching. Their serialized format remains unchanged.
The independently reviewed pre-change oracle in
`scripts/testdata/desktop-execution-baseline.json` is pinned to main
`a9e3db4e6cd9fd41111b58705e4fa54790eb57d7`; its 222 cases cover selection,
admission, receipt source order and verifier serialization with inert adapters.
It is not native acceptance. Preserve its provenance rather than deriving expected
results from the planner. Runtime receipt inputs remain with their existing owners;
the harness hashes current bytes, including the planner and coordinator helpers.

`just desktop-verify --scenario native-startup-library-recovery --require-clean`
selects one Windows-only initial-startup recovery journey, outside every routine
profile. It seeds isolated saved preferences pointing to an owned regular file,
observes the real recovery screen, cancels and reopens the native library picker,
selects an owned usable library, then restarts the application to verify the saved
choice. The invocation library override is absent in both hosts. Per-host process
identities, positive cleanup, immutable fixture copies, preference preservation,
generation-bound IPC and screenshots are retained; host generations are evaluated
independently after restart. It does not reset the platform default, open a normal
user library, or establish another platform or physical controller claim.

`just desktop-verify --scenario native-startup-network-diagnostic --require-clean`
is a standalone Windows diagnostic outside ordinary profiles. It makes one
explicit read-only native auth-status call, retains only success or an allowlisted
error code, counts existing error banners, and verifies unchanged ready library
identity, root and generation. It uses the ordinary isolated scope, three-minute
watchdog and identity-bound owned-process cleanup; it starts no install fixture
or game and changes no credentials. Normal application startup/background calls
remain unchanged. Completion means diagnostic coverage, even when the observed
network call fails. It proves neither historical banner attribution nor a causal
repair, healthy network, or a product acceptance pass. Transport/identity failures
retain the incomplete coverage phase without raw errors or automatic retries.

`just desktop-verify --scenario native-startup-preferences-recovery --require-clean`
selects one Windows-only saved-preferences failure and recovery journey, outside
routine profiles. It retains malformed preferences and player-data before copies,
checks the actual startup diagnostics and absence of the normal workspace, and
proves owned host-tree exit before externally repairing only the fixture's saved
choice. Two independent restarts check the usable workspace, saved selection,
library identity and player data. A six-minute harness watchdog covers the
initial refusal, both restarts, and owned-process cleanup. The failed-startup
screen keeps its main landmark and announces the failure in
the error paragraph, with native accessibility evidence retained.
Technical labels retain their exact spelling while wrapping within their column;
the scenario checks actual label/value separation and requires no unresolved
accessibility items on the observed failure screen.
This is explicit external repair acceptance; it does not prove automatic repair
or platform-default reset. Existing startup
picker and library-switch scenarios still prohibit fixture rewrites on restart.

Selected Steam-entry and game-update reviews seed their own installed port through
the existing owned CLI/core fixture route. Like backup review, they do not first
run the full preparation-and-Play journey. The `full` profile still includes that
journey, and continuity scenarios keep their real dependencies. Owned-fixture
selections register their scenario callers in a context preflight before frontend
or Tauri compilation; a missing required Steam review member such as `open` fails
there before any browser action. This preflight is a wiring check, not native
qualification.

`native-design-system-compatibility` is deliberately exact-selection-only. It
builds the isolated foundation fixture and exercises actual generated styles,
both themes, bundled assets, nested Dialog/Select portals, topmost-first Escape,
focus restoration, and reduced motion. It does not enter `smoke`, scheduled work,
or routine pull-request checks. The ordinary production build rejects the fixture
from emitted assets.

The manual **Native design compatibility** workflow is the narrow exception for
isolated hosted Linux and macOS observations. Linux continues to use the existing
Tauri/WebKitWebDriver harness. macOS builds the app with the explicit
`native-compatibility-qualification` Cargo feature and separate Tauri capability,
then connects the existing Selenium client to WebdriverIO's official embedded
driver. The feature, capability, and HTTP driver
server are absent from ordinary builds. Each dispatch names one current hosted
runner and retains its exact revision, host identity, WebView identity, screenshot,
and result. It has no pull-request, push, schedule, publication, signing, or paid
service trigger. A hosted current-runner pass does not establish a historical or
claimed minimum.

For an unavailable minimum-version host or Steam Deck, build the candidate at the
exact revision with `VITE_PORTCOVE_DESIGN_COMPATIBILITY_FIXTURE=1`, retain the
desktop executable/package and source revision, then run the same exact scenario
through the platform route above. Record the artifact SHA-256, OS/architecture,
WebView engine/version and result. Consume #993's completed stack evidence at its
actual scope and record missing first-beta Windows negative/minimum evidence on
the applicable acceptance owner. Retain Linux-only application gaps for the
subsequent beta under #45/#46 and their existing component owners; useful shared
engine/build checks remain required on their appropriate hosts. Preserve macOS
CI/build and bounded architecture compatibility work;
full Intel/Apple Silicon platform observations belong to #45/#226 during beta
before 1.0, using appropriate native/hosted routes without owner-operated hardware. Steam Deck/SteamOS procedure
preparation and actual-device evidence gaps belong to #51/#217 for the Public beta
follow-up, Required before 1.0; they consume the shared engine baseline without
becoming #993 initial-beta closure conditions. Do not stop fixture development or
turn missing evidence into a pass.

### Choose a verification profile

The curated profiles are:

- `smoke`: native bootstrap/error recovery, keyboard/compact layout, isolated
  application-update preference persistence and updater-state recovery, appearance
  restart, accessibility, injected controller, expanded navigation, workspace
  refresh, and a reviewed install cancelled during a streamed fixture download.
- `presentation`: empty-library, keyboard, isolated application-update preferences
  and recovery, accessibility, controller and expanded navigation presentation checks.
- `restart`: appearance restart and workspace refresh. Positive `--reload-cycles`
  opts this and other profiles into the repeated reload probe.
- `artwork`: owned local artwork and the real native file picker.
- `owned-lifecycle`: external CLI-to-Desktop reconciliation plus reviewed preparation,
  readiness, recovery, settings, channel, backup/removal, source/adoption,
  library-move and CLI-handoff scenarios.
- `full`: smoke, owned lifecycle and artwork. It remains a curated native suite,
  not universal desktop, physical-device, gameplay or human qualification.

Run staged-update composition separately from preparation journeys: its saved
update deliberately remains staged, while preparation verifies an unstaged
fixture preimage. Library layout and preparation cancellation also require
separate fresh libraries because they use different JakII runtime modes. The
planner rejects these pairs, including prerequisite closure, before launch;
ordinary profiles remain unchanged. Do not activate/delete staged evidence or
overwrite fixture modes to combine them. Layout measurement reloads after its
fixture commits and waits for both exact rendered entries before measuring.

Selections containing reviewed backup restore/delete use the finite ten-minute
lifecycle watchdog even in a small focused chain. The three-minute allowance
proved insufficient for preparation, game return and the native backup reviews;
per-action waits and cleanup remain unchanged. Watchdog expiry records an explicit
failed check before stopping the owned driver. Game-return evidence includes
timestamped pre-click, post-click and settled focus/busy/scroll observations; it
waits for readback exclusion to settle without focusing the origin or relaxing
the original focus, connected-control, query/filter and scroll assertions.

`--scenario native-host-publication-recovery` is a standalone instrumented Windows
journey at existing Core install, restore, whole-library move and import checkpoints. It
uses the existing `qualification-fixtures` build feature; ordinary builds keep
`NoLifecycleFaults` and do not read checkpoint controls. The harness owns a fresh
`.qualification-lifecycle` directory beside its library, outside every transfer
payload. Its bounded, nonce-bound `armed.json` selects one exact canonical-equivalent
library root and one finite checkpoint. Core publishes an exclusive observation
marker, then waits at most 120 seconds for an explicit matching release; invalid
controls, collisions and expired waits fail qualification. The marker cannot
authorize operation recovery or process termination.

The same instrumented observer supports `launch_ready_to_spawn` immediately
before Core rechecks retained external-runtime inputs and creates the child.
A qualification harness can change only its own disposable input after the
observation, release the exact nonce and assert a real pre-spawn refusal. This
does not authorize a child process, alter production deadlines or establish
normal exit/gameplay; ordinary builds still ignore checkpoint controls.

The five cases observe install Prepared, install payload Published, restore
Prepared, whole-library move Published and whole-library import Published. Install payload publication precedes
SQLite registration; it is not a post-database-commit crash. Each case independently
matches its real journal/phase and current application identity before forcing
only the captured app tree to exit, without deleting the WebDriver session or
requesting graceful shutdown. Positive application and remaining-driver joins
precede control disarming and fresh startup. Assertions cover committed install
identity, original data and archives, verified restore plus its safety backup,
the move's recovery gate and offered Resume action, one redirected writable
library, and preservation of newer destination saves across repeated recovery.
Import Published instead has a succeeded activity and matching publication receipt;
the imported destination can already open after forced host loss. The harness
explicitly restarts that destination and uses supported bookkeeping recovery to
archive the journal while preserving a newer save and the export inputs. It does
not claim automatic journal archival or an unfinished mutation at that boundary.
The opt-in harness budget is 720 seconds instead of the generic single-scenario
180 seconds to contain five bounded checkpoints, joins and fresh hosts. Product
cancellation, shutdown, lock and network deadlines remain unchanged. The separate
Core import Published observer runs only in the fifth case. These are
instrumented fixture process-loss observations, not OS shutdown, installed-release
or Linux qualification; preserve failed or incomplete captures separately.

`--scenario native-registered-source-reuse` is an opt-in standalone Windows
journey using the normal catalog and ordinary managed releases for
`2ship2harkinian` and `zelda64-recomp`. Set `PORTCOVE_SOURCE_REUSE_ORIGINAL` to an
absolute Majora's Mask USA 1.0 ZIP. The existing Core preview checks identity
before Desktop registers the owned copy once, reviews the alternative without
another original picker, and exercises same-content moved-file repair and
substituted-input refusal. Existing owned-session observations bind each actual
managed launch and positive exit. These process observations do not establish
runtime rendering, gameplay, unsupported-edition native acceptance or assistive
technology behavior; retain those observations separately on the owning issue.
Raw original and runtime files are private inputs, excluded from public artifacts.
For actual runtime observation, optionally set
`PORTCOVE_SOURCE_REUSE_RUNTIME_OBSERVATION=operator`. The same owned harness
then waits at most 300 seconds for each exact game to exit while the operator
observes and closes its window. It records identity-bound exit observations;
operator close intent and usable rendering require separately retained UI
observations. It does not fabricate an automatic close request or turn a failed
Core outcome into success. Without this option, ordinary automatic close remains.
Later independent observations can continue after a known nonzero game exit only
after positive game/supervisor quiescence and unchanged registration/storage
bytes. Such a Play failure still forces the final aggregate case to fail; source,
security, cancellation and collection errors abort immediately.
The real-input CLI preview and reinspection calls have a finite 60-second harness
budget; ordinary metadata reads retain their 15-second default. A preparation
failure before any driver/App launch records a separate prelaunch diagnostic,
without claiming process-exit proof. Every attempted launch still requires the
existing identity-bound positive cleanup before resource release.

`--scenario native-real-prepared-runtime` is an opt-in standalone Windows journey
for the two selected real user-prepared definitions, `dkc3-recomp` and
`wave-race-64-racewave46`. Set `PORTCOVE_REAL_RUNTIME_INPUTS` to an absolute JSON
file containing `format_version: 2` and
`packages` with exactly those two `port_id` values and absolute `source`, `directory` and
`archive` paths. Each source profile and argument extension comes from Core's catalog;
the two games may use different originals. Archives must match the normal catalog's size and SHA-256.
The bounded regular-file inventory rejects linked paths, copies source and
runtime bytes into the fresh owned output, and records original identities.
The production CLI verifies source and runtime eligibility; no fixture catalog
or qualification feature supplies permission. Desktop then reviews native
folder selection, cancellation, consent, registration, read-only revalidation,
restart/readback, actual launch and ordinary game close, and registration-only
removal. Exact child and supervisor identities establish their positive exits.
Preservation checks allow the definition's game-owned mutable paths while
requiring unchanged immutable runtime bytes, originals and source copies;
registration removal preserves the complete postgame inventory. Failure cleanup
can signal only a separately captured, verified game process tree. This journey
does not establish human gameplay, an installed package, Linux qualification or
catalog support admission. Keep any earlier failed receipts and their limits.

### Capture a game-first scenario

Game-first visual captures scroll to one complete identified target, then let the
shared settled-capture owner wait for fresh, stable geometry before taking its
single candidate image. Every observation still requires complete visibility;
the before/after screenshot equality check rejects changes during capture.
Capture readiness observes the comparison's existing disabled refresh control
while its optional read is pending. A completed or failed read permits capture;
ordinary player choice remains available throughout.

`--scenario native-game-first-installed-picori` is an explicit standalone Windows
journey through `just desktop-test` using normal products and catalog authority. Supply the normal CLI with
`--preparation-cli` and six captured argument files: `--game-first-inputs`
(version-1 metadata), `--game-first-source`, `--game-first-runtime`,
`--game-first-shapes`, `--game-first-logic` and `--game-first-archive`.
It requires no fixture tool or qualification catalog. Bounded regular-file
verification prepares fresh owned copies, then ordinary source review and native
copy confirmation create a managed installation. Upstream release identity stays
separate from Core's adopted version. Library identity, favorite, Play routing,
strict child/supervisor identity, ordinary close and restart retention are checked.
`--game-first-operator-observation` selects the shared finite 300-second exit
observer after strict game identity capture. The owner separately records actual
game-window pixels and its supported close action during that interval; observing
exit does not invent close intent or rendering. Without that flag, the existing
identity-bound native close request remains the close mechanism.
The same journey restarts only its owned application with a loopback refusal
proxy. A new failed Picori update-check activity, its visible failure row and
matching post-action proxy traffic are required before provider-unavailable
preservation receives credit. That branch verifies another installed Play and
retains its own launch/closure artifacts; local refusal without that evidence
stays held. Cleanup restores the application environment and closes the proxy.
This does not deny definition transports or establish total-network offline.
Picori's generated asset directories can contain thousands of retained files.
After game exit, the harness allows up to 1800 seconds for each authoritative
collection result, polling every two seconds. Both normal and provider-unavailable
launches must still finish successfully with exit code zero and positive process
cleanup. Before game creation, each Picori start wait allows 3600 seconds because
normal Core collects and restores the generated retained tree during preparation;
the actual second launch exceeded the former 30-second harness wait while still
preparing. MM retains its 30-second start wait. The finite 11700-second outer budget
includes two 3600-second starts, two 1800-second collection observations, two
300-second operator exit observations and 300 seconds for input custody/cleanup. These are
harness limits; product deadlines and zero automatic retries remain unchanged.
Keep the original 30-second launch-start and collection failures and 600-second recovery timeout
as failed evidence, separately from any result under the calibrated limits.
The owned data inventory allows 8192 entries per directory for Picori's observed
5712-entry generated palette directory. Its 32768-file total, 256 MiB aggregate,
64 MiB member, depth, link and file-hash checks remain unchanged.
When comparing the runtime's retained data, select the required top-level retained
roots before content inventory. Unrelated executable content is checked through its
separate exact runtime identity; it does not widen the retained-data member limit.

Game-first native readback compares independently issued status and workspace reads.
A source import can commit after an internally consistent workspace snapshot returns.
On disagreement, a fresh workspace read must independently confirm a relevant status
transition before the harness repeats its full observation, at most three times and
within the original library generation/root. Unexplained stable disagreements and
malformed responses remain fatal; no player action is replayed.
MM source-reuse readback preserves every registration identity field and one source
record across both installs. Fresh verification may advance `updated_at`; that
observation time must remain a finite integer and never regress between installs.
A timestamp change alone does not prove compatibility; the ordinary per-port plan,
admission and verified installation checks remain required.
An installed Library card may correctly offer `Try launch` while compatibility is
unconfirmed. The native MM check permits that caption or `Play` only with one
installed target, Core's allowed launch action, no blockers/pending setup, and an
enabled unique button; captures still require the exact observed caption at every
size. Trial launch is not reclassified as confirmed compatibility.
Actual runtime pixels require a
separately bound game-window observation. Desktop screenshots, process liveness
and accessibility reports do not establish rendering, gameplay, real saves,
screen-reader use, total network offline or installed multi-implementation behavior.
Missing observations remain explicit in the result; this case does not close #4154.

`--scenario native-game-first-installed-mm` is a separate standalone Windows
journey using normal Desktop, catalog and `--preparation-cli`. Supply
`--game-first-mm-inputs` (version-1 metadata for `majoras-mask/ntsc-u-1-0`),
`--game-first-mm-source` (the original big-endian ROM) and
`--game-first-operator-observation`. Captured fingerprints establish input
custody; Core still decides source admission and installation eligibility.
The case scans and reviews the source through normal UI, installs both 2Ship
and Zelda64 through their ordinary installation reviews, checks grouped choices,
filters and separate title/action layouts, then launches the selected Zelda64
installation once and verifies restart retention. Its 40-minute outer budget
covers two bounded installations, source scanning, operator observation and
cleanup; product deadlines remain unchanged. This case requires its own
uncontended native window and applicable interaction authorization. Source tests
and generated receipts do not establish native execution, runtime pixels,
gameplay, real saves or completion of #4154.

`--scenario native-direct-preparation-recovery` is an opt-in Windows journey
through a real failed owned setup child. Its original source/runtime inputs and
active installation remain unchanged; the actual Core failure supplies the
affected preparation target. The direct error opens that game's existing
detail review after navigation, with the same activity inventory and no repeated
preparation. This is native debug/owned-fixture evidence, not an unfamiliar
upstream failure, installed-release observation or host interruption.

`--scenario native-late-listener-disposal` is a standalone Windows qualification
of actual native operation-listener lifetime during one live Core preparation.
After a renderer reload, two UI-reviewed owned-folder selections have only their
bridge input redirected to the current owned root. Core returns its real
generation changes while retaining the worker; no response or generation is
invented. The probe delays delivery of one completed native listen response
across the second owner remount, then observes the exact native unlisten and
callback removal while the current owner's listener remains registered.
The same preparation ID is cancelled through the current UI and its original
inputs and durable recovery outcome are checked. This controlled bridge-input
and response-delay proof is not a natural library move, transport rejection,
Linux observation, or operating-system shutdown. It is excluded from ordinary
profiles; uncertain interception cleanup invalidates the session.

`--scenario native-host-interrupted-preparation` is an opt-in Windows proof:
an owned setup child reaches its live checkpoint, the identified harness tree
is forcibly terminated without first deleting the WebDriver session, and a new
native host performs recovery. The run checks source, original executable,
active-install and save preservation, retained staging, recovered activity and
cleanup refusal when durable process quiescence is unknown. It then reviews and
confirms a fresh preparation through Desktop, checks a distinct operation reaches
ready, and verifies the interrupted activity and checkpoint remain intact along
with the original source and save. It does not rewrite the recovery journal. The existing `native-interrupted-preparation-recovery`
remains a separate synthetic durable-state and reviewed-cleanup test. Neither
scenario proves OS shutdown, another operation family, installed packages or
another platform.

`--scenario native-minimized-preparation-continuity` separately qualifies one
owned live Windows preparation completing while the actual native window is
minimized, then restoring current ready state without duplicate work. It uses
real WebDriver window commands, the existing permitted native minimized-state
read and renderer visibility; unsupported commands or contradictory readback
leave this row unproven. A separate live process snapshot preserves the worker
identity without replacing the final cleanup inventory. The fixture's natural
30-second completion and the three-minute harness bound remain unchanged.
Source, original executable and saves must survive; successful preparation may
legitimately activate a new installation. This is not suppressed-event, shutdown,
installed-package, minimum-OS or other-platform qualification.

The runner performs the desktop doctor and storage preflight, verifies that the
pinned Selenium workspace package resolves, builds or exactly reuses the frontend
with embedded assets, asks Cargo to validate/reuse the Tauri application, builds the CLI/probe only for owned-fixture
scenarios, chooses unused consecutive driver ports, acquires the shared native
session lock, creates a fresh run directory under
`PORTCOVE_OUTPUT_DIR/desktop-verify`, and prints the retained evidence path. It
never installs packages or provisions drivers. Follow the reported bootstrap or
frozen-install remedy when a prerequisite is missing. Use `--require-clean` for
final evidence; dirty source is allowed and recorded during iteration.

Before acquiring its own native session lease or building, `desktop-verify`
executes the installed package's declared Vite+ executable with `--version`,
using the same launcher, Desktop cwd and signing-filtered environment as
`build-frontend.mts`. The observed version must match its installed package
metadata; workspace package readiness separately checks the declared graph.
A ten-second deadline and 16 KiB per-stream cap bound the probe. The fresh
run directory retains `frontend-command-preflight.json` even on failure.
Corepack and a global Vite+ are not operation prerequisites. Cached tool metadata
cannot substitute for this command.
`--plan` reports command-file availability and an unobserved version without
executing Vite+, installing packages or acquiring a lease. An inherited caller
lease remains the caller's responsibility.

Direct desktop verification resolves the checkout and Cargo target output keys
together before build admission. Nested Rust/browser phases validate the inherited
reservation; an outer caller that reserved only one output is refused rather than
upgraded. Physical aliases share one key. Doctor and build/harness commands use
the same checkout tool environment, and doctor runs before the native-session
lease. Missing prerequisites retain diagnostics and the normal explicit bootstrap
remedy; verification does not provision tools. Help, scenario listing and planning
do not acquire capacity or a native lease.

Native plans selecting `qualification-fixtures` list and run the existing Core
checkpoint tests before frontend and application builds. The selected inventory
must be nonempty, unique and fully executed without skips. This is scoped native
feedback, not a new qualification requirement for ordinary changes.

Root Node and Desktop native-helper test commands are maintained in `scripts/node-test-suites.json`.
Its format-2 registry gives each test file one ownership record with
`[suite, position]` memberships; suites retain their existing runner arguments.
Positions are unique nonnegative safe integers within a suite. Gaps allow new
records without renumbering others, and independent positions preserve suites
with different execution orders.
Optional `ordinary_families` membership on that same test record supplies the
ordinary selector's shared contract families. Add/move a test in the registry;
do not synchronize another filename array in `ordinary-validation.mts`.
Semantic safety input-to-family relationships (such as process containment) stay
explicit in the selector. Cargo's bounded offline `metadata --no-deps` output
supplies ordinary workspace package names and locations for Rust inputs, with
`RUSTUP_AUTO_INSTALL=0` so selection never provisions a missing toolchain; missing,
ambiguous or unavailable metadata retains conservative unknown/workspace coverage.
Prose-only selection does not invoke Cargo, and no dependency graph crawl or
persistent package cache is introduced. Legacy format-1 inputs remain readable for
existing callers and fixtures.

Add, rename or remove the ownership record, then run `node scripts/node-test-suites.mts --write`
to update its annotated direct commands in CI, Just recipes and the Windows
qualification wrapper. `--check` verifies actual executable arguments without writing.
Verification resolves complete ordered executable arguments against unique family
signatures; removing authoring comments preserves the same routes and invocation
multiplicities. Labels alone cannot establish execution. Present labels must
remain consistent with their commands so later regeneration cannot silently
change a route. Surrounding conditions, platform owners, filters, error handling
and the Windows mutex envelope remain independent eligibility checks.

A file that imports Desktop-owned version policy may declare
`desktop_dependencies: true` in its ownership record. Hosted ordinary selection
uses those records to provision Desktop packages for the actual selected consumers;
qualification and release-security provisioning remain explicit. Membership and
this prerequisite change together in the same record, rather than separate
filename allowlists. Legacy records without the optional prerequisite are unchanged.

The `native-tools` family owns every `apps/desktop/scripts/*.native.test.mts` file.
Both direct Windows CI steps render its explicit files and required structured reporter;
the actual Vite `native:tools` task resolves the same registry at configuration load.
`--check` also reconciles native discovery. Required contract tests protect its local
and CI consumers, and native-file additions, renames, deletions and consumer changes
select that inventory contract. Root precommit inventory remains scoped to root tests.
Existing aggregator imports and complementary invocation routes are retained.

Flags, file order, storage wrappers, native prerequisites and platform ownership
remain explicit in those actual consumers. Dynamic diff-selected `ci-baseline` routes retain their separate
routing contracts; registry membership is not execution evidence.

A reviewed duplicate may declare an exclusive platform owner in its existing
record, for example `"qualification": {"linux-x86_64": "frontend-full-4"}`.
The executable inventory then requires exactly one active, complete-file
qualification invocation on that platform in the named suite. Disabled steps,
wrong directories, filtered invocations and another Linux producer cannot stand
in for that owner. This opt-in contract currently covers five reviewed duplicates;
other runner images, prerequisites, complementary filters, Windows and local
memberships retain their independent routes. Changing a test's path still changes
only its ownership record before regenerating commands.

The [October 25 concurrency investigation](qualification/test-execution-measurements-2026-10-25.md)
retains separate pure, Git-heavy, child-process and Windows-control measurements.
Its failed Git run provides no basis for changing global concurrency; required
serial families remain serial.

Workflow contracts are grouped by responsibility: `ci-workflow.test.mts` retains
the shared integration gates; `ci-{frontend,native,release,rust}-workflow.test.mts`
owns the corresponding workflow policy. Pure Windows archive/partition contracts,
retained native-backup bytes and real toolchain-reader controls live beside their
owning modules. `ci-workflow-fixture.mts` only loads read-only source fixtures and
registers no tests. Existing integration consumers select every companion;
declared removals and renames retain the surviving contracts. Python setup follows
the Rust policy suite that actually invokes it, including declared test renames.

The optional Vite+ pre-commit hook checks the staged registry and executable
consumers together when relevant tests or inventory inputs are staged. It uses
the same assertion as CI: each indexed root test needs a qualification consumer
and a local recipe. Comments, disabled jobs/steps, wrong lanes and stale paths
cannot register coverage. The Windows payload counts only through an active
caller and its independently pinned mutex/cleanup/exit envelope; changes to that
envelope require an explicit custody review and expectation update. Unstaged
workflow/recipe/registry edits cannot conceal an incomplete commit. The check
does not modify either tree; normal staged formatting follows only after success.

`node scripts/qualification-coverage.mts` validates the parsed workflow against
the maintained qualification inventory. Supported conditions are normalized outside
string literals. The actual pure matrix producer is checked against independent
platform/runner/partition tuples, then connected to active workflow consumers and
the protected aggregates' dependencies and result bindings. Display names and
comments cannot satisfy coverage. The Windows Core archive retains a frozen
pre-change PowerShell selection oracle for all five workers and eight invocations.
The producer compares original and reused selections; consumers verify the bound
archive and phase inventories. Guards retain the producer, every independent worker
and their attempt-scoped transfer. Partition changes require reviewed oracle and
runtime parity evidence. YAML layout and folded
equivalent conditions do not change the inventory. Actionlint retains ownership
of the broader GitHub expression and workflow syntax checks.

Native helper dependencies are declared in
`scripts/native-helper-dependencies.mts`. Literal PowerShell dot-source imports
and wrapper imports are checked against the declaration (using the Windows
PowerShell parser for dot-source enumeration). Missing, escaping, dynamic or
undeclared imports fail. The harness captures deduplicated actual helper byte
identities before launch, including conditional dependencies, and retains them
in failed receipts. Format-2 historical receipts remain unchanged; declaration
coverage proves captured source inputs, not execution of every helper branch.

Frontend reuse is fail closed. A platform/architecture-specific record under the
configured temporary directory hashes every declared Vite input, the exact Node
and pnpm versions, all `VITE_`, `TAURI_`, and `NODE_ENV` inputs, and every byte in
`apps/desktop/dist`. Missing, malformed, linked, added, removed, or changed inputs
or outputs run the normal frontend build and replace the disposable record only
after success. An exact match leaves `dist` untouched so a harness-only or
catalog-only rerun does not manufacture a Tauri relink. Cargo still runs on every
verification and remains the native dependency/build authority; the selected
native scenarios always execute in a fresh evidence directory. The run metadata
records whether frontend bytes were rebuilt or reused, while source revision and
`--require-clean` evidence remain independent and unchanged.

### Coordinate focus and session ownership

Every native run can take focus and send input. The shared lock serializes
Portcove qualification runners across worktrees, but it cannot prevent unrelated
user input. Announce the foreground run and establish an uncontended window.
Malformed or live lock ownership is never removed; a valid lock is reclaimed only
when its recorded PID is positively absent and the owning operation proves quiescence; unknown native ownership is retained.

When the native runner reports a live owner, treat that as resource contention,
not a harness timeout: preserve the report, continue noninteractive work, wait for
the named runner to finish, and rerun the same exact scenario or profile. There is
no lock override. A watchdog timeout after acquisition is a separate failed run
and follows the retained-evidence diagnosis in the desktop-verification skill.

Focused and small-profile runs retain the three-minute whole-harness watchdog,
except where `desktopHarnessDeadlineMs` records a measured allowance: library move
(300 s), interrupted preparation recovery (420 s) and the Steam entry/batch
journeys (600 s).
The November 17 combined ordinary owned-workflow run at `eb33f3b` reached backup
restore before its 20-minute watchdog stopped the driver. Combinations executing
more than eight scenarios, including the preparation prerequisite, now allow
40 minutes. The established eight-case owned-ready group keeps 20 minutes;
standalone allowances, product deadlines and zero automatic retries stay unchanged.
The same run's workspace read took 23.926 seconds while cancellation became
durable. Post-navigation cancellation and game-return settlement now use the
existing 60-second native refresh/launch allowance with distinct failure labels.
Held-assessment refresh also uses its existing 60-second readiness allowance;
strict injection/restoration failures are recorded without replacing the primary
wait error. The original timeout and downstream connection failures remain failed
evidence; only a fresh exact-source run can establish completion.

The opt-in Windows `native-library-switch-recovery` scenario uses only owned
libraries and saved preferences. A canonical alias of the open saved library
keeps its generation, identity and preference bytes. The real picker returns
focus after the player closes the no-change review. A recognizable SQLite
library with a future schema is then refused. The review retains the Core-owned
summary, exposes the redacted schema reason and version under technical details,
and preserves the active workspace, saved choice and fixture bytes. A successful
switch and independent restart retain the new saved choice. A controlled edit
to the owned preference file changes the startup choice, and the same open
library can then be saved explicitly without reopening it. Both process trees
use the existing identity-bound, root-inclusive positive-exit checks. The scenario
does not open the real platform-default library, redirect Windows known folders,
or establish installed-package, physical-input or platform-default-reset evidence.
Owned-lifecycle and full sequences use a bounded ten-minute watchdog because they
compose more than eight independently bounded scenarios; this does not change any
scenario's operation, UI wait, confirmation or process-shutdown timeout.

Windows native `Wait` keeps the captured identity inventory unchanged. When a
protected process hides its .NET start time, readable CIM creation time may prove
that the PID now belongs to a different incarnation. Values within one millisecond
remain ambiguous because the providers can differ in precision. Missing CIM
metadata, an inaccessible same-incarnation image or unknown identity fails closed;
it never establishes exit or permits termination. Only the existing exact-identity
path can wait for a still-matching process. This fallback changes no stop mode or
lease-release requirement.

For low-level harness diagnosis, the existing command remains available:

Run `./scripts/bootstrap-quality-tools.ps1 -Desktop` to cache pinned
`tauri-driver` and, on Windows, detect the installed WebView2 runtime and provision
the corresponding Microsoft EdgeDriver. The bootstrap verifies the reported
driver/runtime version and Microsoft's Authenticode signature. Ambiguous runtime
discovery or any verification failure is fatal. Linux needs WebKitWebDriver and a
graphical session.
The external driver path adds no automation plugin to the product. Native macOS
execution is not supported by this harness.
The pinned Selenium client connects to the explicitly started driver server;
the harness does not invoke Selenium Manager or provision browsers automatically.

Build the frontend and a desktop binary with embedded assets using the storage
wrapper (`pnpm --dir apps/desktop build`, then `cargo build -p portcove-desktop
--features tauri/custom-protocol`). A plain debug build expects a Vite server and
cannot establish the packaged-assets smoke claim. Then run:

```powershell
just desktop-test --app <absolute-desktop-executable> --output <new-absolute-directory>
```

Cached drivers are the default. Explicit absolute `--driver` and `--native-driver`
overrides remain available for controlled qualification. The output parent must
already exist. `--port` defaults to 4444 and the native
driver uses the following port; choose unused ports. The new output directory
contains an isolated library, host and application-update state files, WebView2 profile on Windows,
screenshots, bounded driver logs, accessibility results and `evidence.json`.
Never reuse a failed run directory or point this harness at an existing library.

Default-cover display/cache observations can use repeated `--cover-port-id ID`
arguments for at most 16 unique accepted mapped ports. Omission retains the full
mapped-catalog observation. Unknown or unmapped IDs refuse the selection;
cache observations must include `dkr-r` for the existing missing-cache negative
control. The control withholds the accepted original displayed by the DKR-R
Discover card. Selected ports receive detail observations as well as card
observations. When a whole-game card displays another port's cover, the report
records that cover's port and mapping separately from the selected implementation.
A card without a primary mapping leaves the card sample empty and checks the
selected implementation in Detail. The report records the request, scope, and
available mapped denominator. A focused result is not whole-catalog evidence. This option
requires `native-default-cover-display` or `native-default-cover-cache-conditions`;
it does not change image acceptance, cache policy or the frozen cohort's fallback
credit.
Linux cache restarts reuse the existing driver birth-identity and descendant-exit
observations. Cache fixture changes and replacement startup wait for the complete
captured process set to exit, so a surviving server cannot supply a session with
the previous environment. Unknown exit refuses the restart and preserves failure.
Reconnect readiness polls root presence and loading state as booleans inside the
webview, retaining the separate 30-second waits without transporting DOM handles.
Matching-birth Linux zombies count as exited execution and are retained as exact
`unreaped_terminal` observations with `all_reaped: false`. They cannot serve the
old session. Reaping remains a separate outer-supervisor cleanup observation;
these restart receipts do not claim complete process disappearance.
Full-catalog cache observations require zero rejected image-host requests before
the missing-cache control. Explicit selections instead record the aggregate
host baseline alongside selected cache digests and rendered images. The control
requires fresh rejected traffic and the withheld DKR image's honest fallback;
host-level counts do not attribute a request to an individual image.

The native harness opens application windows, takes focus and sends keyboard
input in the current desktop session. Its isolated files do not isolate the
keyboard or pointer. Run it in a dedicated graphical session or an agreed window
when the desktop is not in use. If concurrent input interferes, retain the failed
evidence and defer the native rerun; background unit tests and builds can continue.
Do not qualify a native run from a session with uncontrolled input.

To exercise explicit preparation, additionally pass `--preparation-cli
<absolute-CLI-executable> --preparation-tool <absolute-owned-probe>`. Build the CLI
from the same source and compile the repository's
`crates/portcove-core/src/testdata/host_tool_probe.rs.txt` with `rustc --edition=2024 --crate-name
portcove_host_tool_fixture -o <absolute-owned-probe>`. These optional scenarios
adopt copies of that redistributable fixture into the new test library, register
synthetic sources, review and confirm preparation through the actual UI, exercise
Play without setup, and cancel an active native setup through the UI. They do not
acquire upstream artifacts or establish game compatibility. CLI/tool hashes and
the additional harness source are retained in the evidence inputs.

The cancellation scenario navigates away while owned preparation is running,
reconnects to the durable activity and requests cancellation there, then navigates
away and returns after the terminal outcome. It restarts the renderer before
verifying the retained setup log through CLI and Tauri, rejects stale-library log
reads, opens both output streams in the activity view, and exports a redacted
support bundle. Its dependent interruption scenario uses real core startup recovery
to produce the distinct failed/attention state, then verifies the actionable failed
row and incomplete phase capture after navigation and again after renderer restart.
Incomplete capture and quota behavior are separate core fixtures. These logs
contain owned synthetic output, not evidence of actual game compatibility, a
physical process crash or resumable preparation.

The owned readiness scenario temporarily omits one prepared fixture's assessment
from the renderer's actual status responses. It verifies disabled Play and Continue
routing to review, while the CLI independently confirms unchanged launch counts
and positive core readiness. Restoring actual responses restores Play. This is a
synthetic transport-omission check, not evidence that core emits missing readiness.
The harness records the injection, restoration, accessibility scan, and screenshot.

The optional interruption scenario deliberately resets only its owned test
activity to the durable state preceding a terminal update. Node's built-in SQLite
API is confined to a separate fixture module, whose hash is included in the run's
inputs. A fresh CLI then executes real core recovery; Tauri and the native UI
must show the same retained failure and incomplete log. The fixture verifies
that an unconfirmed cancellation is not reported as successful and that the
active installation remains unchanged. This is simulated durable interruption
with native adapter observation, not a physical process-crash qualification.

The same owned fixture also checks the desktop's game-update settings: changing
a selection stays local until Save, and saving leaves active/staged/previous
installations and the activity ledger unchanged. This does not download a game
update or establish live upstream update compatibility.

The optional native channel scenario checks Ghostship's read-only channel and
re:Blue's explicit Stable/Rolling selection, rejects stale library requests, and
verifies persistence after frontend restart. Selecting a different channel may
request reviewed upstream release metadata; it never downloads or installs game
artifacts. Failed metadata retrieval remains separate from a saved channel.

The smoke scenarios exercise native IPC/bootstrap, an empty library, a rejected
operation with usable state afterward, keyboard focus/compact layout, appearance
persistence over a real process restart, automated accessibility checks, one
reviewed install cancellation, and a committed-install refresh failure. The install
scenarios build a qualification-feature binary, create a checksum-pinned artifact
and catalog copy inside the fresh run,
serves only that artifact from an ephemeral loopback address, and records the exact
request, cancellation, staging absence and successful fresh-review retry. The
second synthetic port proves a committed install remains successful while immediate
workspace reads are temporarily unavailable, retains the last view as explicitly
stale, and retries the workspace read without repeating install review, download
or install mutation. A separate generation-bound orphan discovery can occur
during the retry observation; the harness records it separately from the install.
The
qualification feature accepts only an absolute catalog file and loopback HTTP URL;
default and shipping binaries ignore the fixture variable and continue to require
HTTPS direct manifests. The fixture proves native progress/cancellation and safe
retry plus refresh recovery, not upstream availability, game compatibility,
gameplay or human acceptance.
Core/component tests and human acceptance remain separate. An incomplete report is
not full desktop qualification.

### Restart and recover a Windows test session

Windows restart checks capture the exact driver-owned application and child
process identities before closing the session. Before reusing its WebView profile,
the harness waits at most five seconds for those processes to exit; it never kills
them to satisfy the check. Process IDs with different creation times are treated
as exited identities. `just development-tools` exercises live-process timeout,
later exit, stale identity and ambiguous discovery using owned Windows processes;
these platform-specific tests are explicitly skipped on other hosts.

Owned-process discovery validates creation times at every parent link, including
the selected driver. A parent created after its apparent child cannot establish
ownership. Missing timestamps and cycles cannot establish
ancestry; equal timestamps remain valid for the operating system's time
resolution. Only exactly one matching application permits native confirmation
or shutdown observation. Refusals report matching/descendant counts and missing
image-path counts without guessing ownership. The regression fixtures model
stale parent references independently from the live-process checks; they do not
claim to reproduce an observed operating-system PID reuse. This follows the
[Windows parent-process identity contract](https://learn.microsoft.com/en-us/windows/win32/cimwin32prov/win32-process).

Direct embedded-application snapshot refusals identify the first failed parent,
creation-time, executable-path or hash check. Diagnostics omit command arguments,
environment and file paths. Rejection publishes no snapshot and grants no cleanup
authority; it does not establish the cause of an earlier generic identity failure.

For bounded diagnosis, `--restart-cycles 1..10` repeats the actual process restart
and records preference persistence and shutdown observations. `--reload-cycles
0..25` optionally adds repeated renderer reloads and concurrent read-only native
requests matching the five ordinary library refresh calls. It records the first
failed batch without retrying it. The defaults remain one restart and no extra
reload probe, within the existing three-minute harness deadline. Partial reports
and failed runs remain evidence; a later pass does not establish a root-cause fix.

`development-evidence.mts` writes format version 2 observations with a full
revision, executable hash, method, selected/setup/excluded scenario inventories,
cycle counts, source cleanliness, phase timings, explicit gaps, qualification
completeness, scenario outcomes and hashed artifact references. Setup needed to
create isolated fixture state is recorded separately and never counted as a
selected scenario pass. It never overwrites a report. Artifact references are
local paths; retain the directory when handing off results. The revision is source
context, not proof an externally supplied executable was built from that revision.

## Rust test runner

Use `just rust-test` and the cargo-nextest version pinned in the existing quality
manifest. The standard wrapper prepares native test fixtures and retains the
repository's scheduling configuration; doctests run in Cargo separately. Do not
duplicate this orchestration in a skill or a competing recipe. Record cold
compilation separately from warm test execution when comparing performance.

The wrapper reuses only its unchanged compiled host-tool probe and containment
supervisor. It keeps those products beside the selected Cargo target, under
`<target>.portcove-rust-support/v1` (`target.portcove-rust-support/v1` by default),
keyed by exact source, compiler/sysroot/resolved-tool bytes, target, arguments,
and relevant compiler environment. Cache entries and fresh copies are verified
by bytes and mode; candidates publish atomically, corrupt or interrupted entries
are rejected, and only eight identities per product are retained. Preparation
leaves a new Cargo target absent so Cargo can initialize its own cleanup marker.
The previous nested cache remains untouched; support executables rebuild in the
new location. See [storage layout and cleanup](DEVELOPMENT-STORAGE.md#clean-up-verified-disposable-content).
Every run still allocates a new temporary fixture root and executes fresh nextest,
containment, mutation, process, and cleanup evidence. `[rust-support]` lines name
the product, `built` or `hit` outcome, short fingerprint, and preparation time.
They are preparation provenance, never a test pass or authorization record.

The wrapper owns one shared-host heavyweight Rust-validation slot across Portcove
worktrees. Supported local-check and aggregate recipes acquire it before each
expensive Cargo check, Clippy, nextest, or doctest process, so compiler work from
one worktree cannot starve another worktree's timed tests. The lock is released
between those stages; formatting, JavaScript/UI tests, research, editing, and
review remain concurrent. The wrapper publishes complete lock metadata atomically, records an owned
containment supervisor, and only then opens the supervisor's launch gate for the
pinned exact command. Linux prepares the first-party adopting reaper through the
existing source/compiler/flags/platform/environment-bound support cache. The
reaper is the wrapper's direct child and becomes a subreaper before launching a
Node child in its own process group. A private handshake binds that child's birth
identity, parent and group before registration; its launch gate still precedes
the guarded payload. The wrapper monitors and reaps the helper while registering
the separate Node group. The wrapper channel accepts an anonymous pipe or a connected
Unix stream socket whose peer matches the wrapper PID and supplied birth identity.
Readable EOF closes the group; unexpected bytes fail closed. Wrapper pipe loss
closes that anchored group; reaper pipe
loss makes the Node supervisor close its own group without inventing a receipt.
While the payload runs, the reaper collects exited adopted children with
nonblocking waits so their original process observers can confirm settlement.
The direct Node supervisor remains unreaped to pin the original cleanup group;
early child reaping does not publish a final cleanup receipt.
The reaper stays outside the killed group, drains direct and adopted children, and
publishes an atomic positive receipt only after actual group absence and completed
reaping, within the existing five-second cleanup bound. If procfs omits
`task/<pid>/children`, Linux cleanup
uses a bounded process-stat inventory to find only the reaper's direct children,
then revalidates each parent before signaling; it still requires completed reaping
and actual group absence. An unreadable or incomplete inventory fails closed.
A failed, missing or late receipt, failed handshake or failed reaper exit preserves ownership and the
invocation's original evidence directory. Other Unix hosts retain the detached
group and out-of-group watchdog; Windows retains the kill-on-close Job Object.
A new acquirer still requires valid cleanup evidence before reclaiming a dead
wrapper and supervisor. Nested inherited commands stay inside that existing containment.
Ctrl-C and termination requests close the owned outer containment and return the
conventional 130 or 143 status; signal listeners are removed after the command.
It refuses to overlap a matching live owner and waits up to 60 minutes by default,
separately from every test or command execution deadline. It reports the owner's
PID, workspace, command, start time, and monotonic queued time immediately and
every 30 seconds, then reports acquisition. Live-owner identity is polled every
five seconds rather than launching four probes per second. Each Windows or
Darwin identity probe uses repository-required PowerShell 7 and separately fails closed after five seconds, so it cannot
hang indefinitely but can add one bounded probe interval to the polling limit.
`PORTCOVE_HEAVY_RUST_WAIT_MS` may select a shorter explicit admission limit from
`0` through `3600000` milliseconds; this changes only queue waiting, not any
nextest, Node, product, cancellation, or cleanup deadline. A wrapper failure does not make a
still-running recorded supervisor stale, registration failure cannot launch the
guarded command, and cleanup evidence proves the detached Unix process group or
Windows Job Object has closed. Any survivors are
terminated by that containment; failure to prove quiescence retains the lock rather
than admitting overlap. PID reuse does not transfer
ownership because the exact supervisor identity must also match. Legacy numeric
descendant records are never reclaimed automatically. Darwin uses a
per-process title marker for the wrapper and a launch-environment marker for the
nextest supervisor rather than its second-resolution displayed start time. The
previous timestamp identity remains readable only to classify and migrate a
legacy lock record during this transition.

For a local timeout or apparent stall, run the supported recipe once and keep its
owner/elapsed diagnostics. Queue waiting is not test execution: leave a live
owner in place, or cancel only the queued command with Ctrl-C if other work is
more useful. If the finite admission limit expires, ownership is unreadable, or
cleanup cannot prove quiescence, preserve the exact message and inspect the named
PID/workspace before retrying. When the recorded containment is not proven
quiescent, preserve the lock and report the missing exit/cleanup evidence; do not
keep rerunning expensive checks while that condition remains false. Do not kill
another worker or use direct Cargo/nextest to evade admission.

Correctly engineered manual recovery is permitted when the maintained route
cannot interpret a task-owned damaged record or represent independently proven
quiescence. Follow [owned resource recovery](reference/owned-resource-recovery.md):
prove ownership and exit, preserve exact preimages, coordinate with the actual
acquirer, validate and independently review the bounded mutator, and verify its
readback before resuming through the normal guard. A verified later host boot can
prove earlier processes have exited; age or an absent PID alone cannot. Retaining
a malformed leaf is not permission to clear foreign records, invent a cleanup
receipt or claim the interrupted command passed. Existing task authority covers
this necessary recovery; a missing automatic route alone does not require
another permission request.

At a real safe checkpoint before an authorized environment replacement, use the
existing source and evidence channels to preserve the essential continuation:
exact commits, branches/refs and uncommitted work; current ownership and
current qualification boundary; and the original acceptance/failure evidence
referenced by that work, including incident identities, locks and receipts.
Verify newly preserved originals incrementally by identity, checksum and readback;
retain earlier verified evidence at its original scope instead of bulk-exporting
everything at every checkpoint. Reproducible dependencies, build outputs and
caches are distinct from irreplaceable source and evidence. Unreferenced optional
historical payload can remain on the retained host with its access limitation
reported. Missing essential evidence remains unknown; record its exact gap and
resume condition on the owning issue/PR under the preservation requirement. An authentication/export
failure belongs to the existing platform channel, not a credential workaround or
a new backup service. Keep the failed host and its originals intact; a fresh
environment and a repaired supervisor do not turn its old cleanup into success.
Even a successful managed-payload receipt does not prove the outer adopting helper
was reaped by a non-reaping PID1 after whole-wrapper loss.

After admission, diagnose any nextest timeout as a
separate per-test failure and retain its run ID and last completed phase.
Direct Cargo commands are outside this guard, as are native desktop sessions,
which retain their separate focus-taking lock and evidence rules. `--prepare-only`
compiles the hosted fixture without taking the local heavyweight slot because it
does not execute nextest.

## Targeted safety experiments

The core property tests generate archive-path aliases and digest/scope combinations.
Run `cargo test -p portcove-core --lib property_` through the storage wrapper.
For an opt-in Linux campaign against the ZIP, 7z, TAR.GZ and TAR.XZ download
readers, the separate cargo-fuzz workspace in
[`crates/portcove-core/fuzz`](../crates/portcove-core/fuzz/README.md) uses the
optional `cargo-fuzz` pin, the dated coverage nightly and its own committed
lockfile. It documents what its lock checks do and do not enforce. Ordinary checks do
not build or run it.
For an opt-in Windows Core path investigation, `just rust-coverage` uses the
optional coverage tool pin and a separate dated nightly compiler with matching
LLVM tools. It records discovery, original test outcomes, actual branch counters
and source/compiler/target/feature-selection provenance in a fresh packet. See
[measured coverage](reference/test-coverage.md#rust-path-branch-investigation)
for setup, boundaries and retained failure evidence. Ordinary checks do not install
or execute this tool, and no coverage percentage becomes an acceptance threshold.

Use the existing mutation tool on a disposable source snapshot with isolated
build output. Windows source copying can fail on frontend dependency symlinks;
an archive of the reviewed Git tree avoids copying those dependencies. A bounded
digest-identity mutation is useful evidence that these assertions detect an
incorrect match; it does not establish mutation coverage for the whole core.

## Unattended execution

Subscription-backed scheduled tasks are not, by themselves, an isolated
engineering controller. They inherit app permissions. Do not schedule candidate
execution with full host access or rely on skill prose to restrict its commands.
Issue #284 owns the separate feasibility/authority proof. No paid API fallback,
credential migration, signing permission or standing merge authority is implied
by these development tools.

The owned preparation harness also exercises backup restore/deletion reviews with
synthetic saved data in its isolated library. It verifies review dismissal,
stale library generation, data changed after review, safety-backup contents,
selected-only deletion, preserved current data/other backups/install identity,
and accessibility of both review dialogs. These are native automated backup
lifecycle observations, not gameplay or human comprehension evidence.

The subsequent owned removal scenario reviews all installed versions, dismisses
without deleting, introduces another real adopted version to reject stale intent,
and rejects an otherwise-valid removal in an old library generation. It then
removes the freshly reviewed paths through the native UI and verifies preserved
saved data, backup contents, source references and bytes, adoption originals and
another game's installation. It records accessibility, a screenshot and exact
removed/preserved identities. Physical interruption remains separate core fault
and platform qualification evidence.

The backup/removal native confirmation scenarios currently require Windows. Their
bounded UI Automation helper selects exactly one application with the reviewed
executable path, verifies its ancestry under this harness's live driver, and only
interacts with the expected title, target text and enabled button. It records the
observed native dialog and tests that renderer application alone leaves the files
unchanged, cancellation preserves them, and explicit native consent admits core
authorization. It changes no product confirmation behavior or test bypass setting.
Other platforms need their own native confirmation observation before qualification.

The owned source-removal scenario uses Settings to review installed-game impact,
cancel both detailed and native consent without removing a reference, reject a
changed registration and old library generation, then remove the freshly reviewed
reference. It verifies unchanged original/replacement bytes, saves, backup content,
other references and the installed game. The same run re-exercises backup and
installed-game reviews through their shared presentation lifecycle. Native Windows
confirmation evidence remains scoped separately from other physical platforms.

The source-intake scenario verifies the registered source's Game Files activity
link when that record is in the eight-item recent preview. In a long combined
run, it asserts the older registration remains in durable activity history but
outside the preview, then verifies the newly recorded discovery activity's Game
Files link. The focused native run exercises the registration link directly.

The owned adoption review scenario copies a harmless fixture through the real
native UI. It verifies exact source/output/saved-data paths, dismissal and pending
or declined native consent, changed saved-data rejection and stale generation.
Confirmed copying replaces matching saved files while preserving the original,
unrelated saves, prior installation, backups, sources and another game. It records
accessibility and compact layout evidence. It establishes no gameplay or physical
interruption claim; existing core publication-recovery fixtures remain separate.

The final owned-library handoff scenario seeds and selects a separate harness-owned
library, then moves it through Settings. Earlier preparation journals remain intact
in their original test library; their required recovery is never bypassed. Before
copying, it checks the recorded installation and source-location consequences,
opens the saved-data inventory, and verifies an exact owned filename in the
compact review. It checks preserved originals, matching saved-data copies, stable active
installation identity, unchanged source references and an advanced desktop library
generation. A prior-generation request is rejected, while the new generation reads
the verified destination. CLI and Tauri identity reads must match before and after
the move, including the redirected old root. The core record canonicalizes its
location so Windows extended-length path spelling does not create adapter drift.
Its accessibility and native evidence remain distinct
from core interruption and physical-platform qualification.

The owned artwork scenario opens the actual Windows file picker, cancels without
changing a choice, selects a generated local PNG independently for cover/detail,
and resets only the cover. The same bounded native-dialog helper may populate the
exact file-name field only in this artwork picker, using a fixture below the new
test output directory. It checks stale library/slot requests, rendered letterboxing,
compact long-title layout, keyboard opening and picker focus return. Temporarily
withholding the owned managed original must retain its choice and leave ordinary
status reads usable; restoring it, clearing thumbnails and restarting the renderer
must rediscover the authoritative selection. The combined smoke harness is bounded
to three minutes. These are automated native observations, not human comprehension,
physical controller ergonomics or artwork-rights evidence.
For bounded artwork debugging, add `--artwork-only` with the same owned CLI/tool
inputs. Its evidence method is `native-artwork-smoke`; it runs the startup checks
and artwork scenario without the other preparation/review scenarios. It does not
replace the combined native regression run at completion.

The native navigation-copy scenario opens the command palette with the actual
host keyboard shortcut, checks keyboard hints and the generic controller-hint
presentation, then expands its labels by approximately 35% at 125% text size.
It checks the compact dialog and its controls for horizontal clipping and captures
a screenshot and accessibility report. The controller input-mode and expanded
strings are explicit presentation fixtures; they do not establish physical button
mapping, translated-language quality or screen-reader comprehension. Component
tests separately observe the progress live region across repeated count updates:
only the phase text changes there, while readable counts remain outside it.

Unknown presentation-state fixtures exercise source results, digest algorithms,
installation actions, destination ownership/availability and activity/update-policy
labels. They use unfamiliar values (including inherited JavaScript property names)
at the renderer boundary. Unrecognized results must remain explicit and neutral;
an unsupported installation plan offers another review, and destination changes
require an explicitly recognized ownership state before offering Apply. These
fixtures do not change core admission policy or claim that current typed core
outputs emit those future values. Core still validates every mutation and stale
review; ordinary known-state behavior remains part of the native regression.

`pnpm --dir apps/desktop test:copy` exercises the static-copy checker and complete
count-message formatter. The ordinary UI test command also runs the checker.
Count messages provide full zero, plural-category and unknown variants, with
number formatting in the selected message language (currently English by default).
Invalid, fractional or unsafe counts select the unknown message. Relocation copy
keeps pending cleanup explicit even when its recorded old-folder list is empty.
Fixtures cover large counts, unavailable counts and additional plural categories;
they do not claim that translated application content has been supplied or that
all existing copy has been migrated to the formatter.

Workspace refresh fixtures cover failed initial loads, retained snapshots, explicit
retry, out-of-order responses, event-triggered failures and separate operation
outcomes. The native smoke also injects one rejected catalog response into its
owned renderer, then uses real native IPC for the explicit retry. It checks the
stale-information notice, retained cards, accessible error surface, restored focus
and absence of repeated mutation commands. The interception is restored in
`finally`, and partial observations are retained. This proves presentation
recovery for a synthetic failure; it does not reproduce or repair an underlying
SQLite locking failure.

### Command-line handoff verification

The command details surface binds the effective library and names the shell whose
syntax it displays (PowerShell 7 on Windows, sh/bash elsewhere). Missing standalone
CLI or original-file paths remain explicit templates. Program path and argument
array are also available separately; a terminal command is not a launcher argument
field. Native discovery does not execute or attest the CLI it finds.

Run `pnpm --dir apps/desktop test:cli-handoff` for the focused checks.
The host shell test sends spaces, apostrophes, Unicode, literal substitution syntax,
metacharacters, empty values and trailing separators to a harmless Node process,
then compares its actual argument vector. Component tests cover missing inputs,
clipboard failure and a late response from another library. Quoting follows the
[PowerShell quoting rules](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_quoting_rules?view=powershell-7.6)
and [POSIX-style single quoting](https://www.gnu.org/software/bash/manual/html_node/Single-Quotes.html).

### Isolated cover cache observation

`just desktop-verify --scenario native-default-cover-cache-conditions --require-clean`
uses the real catalog and a fresh isolated library. It requires the artwork cache
actually be empty before first cover navigation, verifies accepted cached image
hashes, then restarts the same executable with only its child process proxy
environment pointing to a local refusal fixture. The fixture never forwards
traffic or records headers, credential values or request paths. All mapped covers
must render from cached bytes; one removed cache entry must produce actual
rejected backend IGDB traffic and a generated fallback without erasing its mapping.
The exact retained cache bytes are restored while the app is stopped. This live
CDN scenario is opt-in and excluded from ordinary offline profiles. It proves
native development-app display and cache behavior, not installed-package updates,
production content publication, physical devices or human comprehension.

Windows runs retain the native command trace and debug diagnostics. For an
artwork comparison, keep the source, executable, catalog cohort, viewport and
network condition with each observation. Count effective catalog resolutions,
original disk lookups and verification, derivative hits and conversions,
worker admission and base64 output bytes. Use the cached-restart control to
distinguish retained derivatives from same-process reuse. The cover report's
per-card timings are Selenium observations after a search request.

For a focused comparison, repeat `--cover-port-id` for up to 16 accepted
cover mappings, including `dkr-r` for the offline control. Focused cache
runs use the same window size and theme for the cold pass, the same-session
Discover revisit, and the offline restart. The report records the initial
visible primary-cover IDs from the actual artwork frames and checks them against
the admitted listing catalog, including representative directory entries. It records
browser-frame timings from the Discover button click to the first ready image
and the full measured cohort. Collection and companion artwork are outside this
timing cohort. An incomplete cohort
has a null completion time and lists the ready IDs. Individual timing rows
are also retained in JSON Lines if a later scenario assertion fails. Compare only runs with
matching catalog, viewport, visible IDs, and cache and network conditions.

On the same Windows Server 2022 runner, WebView2 158.0.4370.33 development builds
at 1280×800 and 1× pixel ratio showed one visible DKR-R cover in 1,410 ms on the
empty-cache baseline `adc3e990c5cd` and 956 ms on candidate `191faff3c8e4`.
Revisits took 94 ms and 101 ms. After an offline restart with a populated
cache, one visible Banjo-Recomp cover took 5,574 ms and 489 ms. The candidate's
restarted process logged nine derivative hits, zero downloads and zero image
conversions. The baseline logged seven conversions. These are single timing
observations per condition. The candidate passed the four-title cover and
Detail scenario. The baseline saved its timing rows before the later
withheld-original traffic control timed out. [Windows evidence](https://github.com/boburning/portcove/actions/runs/44772705180)

`--scenario native-normal-package-webview-boundary` is an opt-in Windows
ordinary-package case through the existing external Tauri/EdgeDriver route.
Use low-level `desktop-test.mts --app <retained-installed-executable> --output
<new-absolute-directory> --scenario native-normal-package-webview-boundary
--package-evidence <absolute-manifest>`. The manifest binds the clean candidate
revision, exact admitted `pnpm --dir apps/desktop desktop:build --bundles nsis` invocation,
empty qualification-feature list, hashes of the normal Tauri configuration,
Windows overlay and Desktop Cargo manifest, installer, and completed
`test-windows-installer.ps1` evidence. Its retained executable must match the
installed hash. Produce it through the maintained launcher:

```text
just desktop-test --prepare-retained-package --output <new-absolute-external-directory>
just desktop-test --finalize-retained-package --output <completed-absolute-directory>
```

Preparation requires a clean Windows checkout and a new output directory outside
the checkout and Cargo target. It builds an ordinary unsigned NSIS package without
qualification features or signing/configuration overrides, copies the installer
and raw executable under the build lease, then releases that lease before isolated
install/smoke/persistent-data-preservation/uninstall under native admission. Original
process logs, doctor, configuration and file identities remain in that directory.
The resulting `ordinary-package-manifest.json` passes the existing verifier and
binds separate raw UNK, bundled NSS and retained installed executable identities.
The installer script remains the underlying installation mechanism.

Finalization is file-only recovery for a completed original run: it verifies file
bindings, unique bundle-marker substitution and the strict existing package
contract, then writes only missing derived manifest/result files. An unchanged
repeat performs no writes; conflicting or incomplete evidence is preserved and
refused. It never builds, installs, runs a doctor, invokes Git, acquires resources
or changes Registry state. Preserve a failed preparation directory and its logs;
finalization does not turn an incomplete installation into acceptance.

Shared main-window assertions check application-origin assets and legitimate
IPC, unavailable qualification commands, actual inline CSP violation, browser
permission denials and native diagnostics, refused owned-loopback/inactive-origin
navigation and popup requests, and returned-main IPC. Identity-bound root and
descendant exit receipts cover final/failure/watchdog cleanup. This is execution
of retained installed bytes after the isolated installer route, not current
installed-context, signed production, minimum-version or all-platform evidence.
Refused navigation does not prove privileged invocation after remote execution;
earlier instrumented secondary/queued-reply controls remain separate evidence.

The Windows normal-package case also reads the actual workspace catalog and
catalog status, checks the reviewed original-game relationships, and retains
`normal-package-game-first-catalog.json`. That artifact binds the loaded catalog
digest, definition/listing provenance, independent relationship fixture, package
and executable to the executing source revision. It records the exact generated
source document digests, checks the complete loaded population and original-game
identities against those source documents, and checks the historical audit
relationships among the independently reviewed entries. The isolated test profile
turns off automatic catalog refresh so this verifies the embedded cohort. The
source documents, fixture and oracle have immutable input custody. Existing packages use their own matching source and
fixture; the verifier refuses a different candidate revision. A relationship
failure fails the scenario and retains the readback. This read-only observation
grants no source compatibility, installation permission or gameplay acceptance.

For the distinct current-installed Windows case, use the fixed existing launcher:
`just desktop-test --current-installed --installer <absolute-nsis> --package-evidence
<absolute-ordinary-build-manifest> --expected-app <absolute-built-executable>
--expected-version <version> --test-base <absolute-isolated-base> --evidence
<new-absolute-installer-receipt>`. It obtains the existing native desktop lock
and verifies desktop packages, pinned tools and drivers before invoking the
fixed `test-windows-installer.ps1` route. The installer requires that inherited
admission, bound to the same inputs and live owner, before any Registry mutation;
calling its opt-in parameter directly does not bypass preflight. The build manifest has the
same clean revision, exact ordinary build command, empty qualification features,
configuration and installer identities described above. The route verifies those
inputs before installation. It invokes the fixed existing boundary harness after
the installed smoke has closed, while the exact current-user registration and
installed executable remain present, then requires positive owned exit evidence,
the same registration/version and executable/uninstaller bytes, and unchanged
isolated persistent data before uninstall. It does not accept an arbitrary
callback or replace the retained-byte scenario.

The exclusive `.native-doctor.json` receipt alongside the installer evidence
retains tool preflight results, including failed preflight before installation.
The admission receipt retains successful preflight and exact input bindings.
The new sibling `current-installed-boundary` directory retains the immutable
pre-boundary installation receipt, bound package manifest and native evidence.
Its explicit `current-installed` mode accepts only the pre-uninstall receipt;
a completed post-uninstall receipt cannot supply that claim. The final ordinary
installer receipt links the native evidence and its subsequent preservation and
uninstall result. Failure or unproven owned exit stops before uninstall and
retains the isolated installation/journal for the existing recovery procedure.
This supplies only the actual tested unsigned Windows package/current OS row,
not production authority, minimum Windows, another platform or whole #1280/#993.

The same boundary scenario also submits a fixed unreviewed HTTPS `.invalid`
URL and an unknown source-evidence ID through actual main-window IPC. Each
must return its specific structured link-guard code and message; a missing
command, unavailable library or unsupported catalog cannot count as refusal.
Ready bootstrap, generation, selection, library identity and main URL must
remain unchanged across each refusal, with subsequent legitimate IPC working.
This qualifies negative link controls only. It does not establish delivery of
an approved link in the external browser or trust for another webview context.

The boundary scenario also submits one fixed, valid local secondary-window
request through `plugin:webview|create_webview_window`. Before attempting it,
actual window and webview inventories must contain only `main`, with a ready
library, working identity IPC and the established locale. The pinned Tauri
2.11.6 ordinary release must return the command-specific `not allowed by ACL`
refusal; debug-only permission descriptions, missing commands and unrelated
errors cannot satisfy this assertion. Every post-attempt context, locale,
window and webview observation is retained independently, including failed
reads and unexpected creation results. All successful observations must remain
unchanged. ACL rejection precedes option decoding, so this proves refusal of a
validly constructed creation request, not runtime argument validation or IPC
from an executed hostile secondary context. Package/native acceptance still
requires a fresh source and installed-byte binding; these assertions do not
complete the other #1280/#993 platform, browser-delivery or hostile-context rows.

WebView2 documents that cancelled `NavigationStarting` can still issue GET
requests while the host responds. The boundary case records every owned server
request and requires the popup destination to receive none; it does not promise
network silence for cancelled navigation. Native refusal, the preserved main
URL/assets, absent remote fixture execution marker and returned-main IPC establish
context containment. See the [Microsoft cancellation contract](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2navigationstartingeventargs?view=webview2-1.0.4129.50).

### Fixed reviewed hosted validation

Hosted preflight refusal diagnostics identify the rejected condition and retain
bounded child-result facts before preserving the original failure. New telemetry
uses an allowlisted projection, at most 64 KiB of final UTF-8 output including its
prefix and newline. Oversize projections are explicitly omitted; interrupted
captures are marked incomplete. Unknown strings contribute only type, byte count
and SHA-256, never raw output, arbitrary error messages, arguments or environment
values. Diagnostic serialization or logging failure cannot replace the refusal.
Successful selection, provisioning, commands, profiles and execution limits are
unchanged; rejection never starts browser acquisition or validation.

Cargo observation failures retain structured spawn/exit/JSON/inventory facts in
the existing `planning-blocked` report, with no selected plan and exit one. Only
observation mode uses the existing 15-second, offline, locked metadata call; normal
metadata selection retains its execution contract. Unrecognized causes remain
unknown. These diagnostics neither establish a cold-cache cause nor authorize
dependency acquisition, a retry, protected-controller adoption or acceptance.
Previously discarded child output cannot be reconstructed by this repair.

These disclosure rules apply to the new telemetry. Existing inherited stderr,
CLI error printing and parsed `selected-plan.json` retention are separate output
boundaries; the diagnostic projection does not promise whole-job redaction.

For Cloud hosts lacking native build SDKs, use the separately reviewed manual
operations in `native-design-compatibility.yml` after exact source-bound admission.
Keep the existing hosted local-check authority refusal intact. Supply
`operation`, `execution_binding` and `execution_binding_sha256`; no shell command
is a workflow input. Binding format1 names source/controller/base/merge-base/authority,
complete inventory SHA-256, hosted-plan digest, and complete baseline/selected
obligation inventories. Generate the candidate-root structured inventory with
`just local-check --preflight --json`; prerequisite observations are not execution.
Review the baseline obligations independently under the current [QUALITY policy](QUALITY.md#required-hosted-baseline).

`bootstrap` runs `just local-check --fresh` and `just audit --fresh` in separate jobs;
`selected` runs fresh selected validation, `compiled` runs the complete maintained
`pnpm --dir apps/desktop test:adapter-conformance` command, and
`qualification-history` runs the one explicit Linux normal-app native scenario.
`candidate-consumer` runs the existing selected, compiled and history jobs on an
independently admitted exact composition of the reviewed controller and four
unchanged A16 product paths, before controller merge. It remains execution under
test; it supplies neither controller trust nor bootstrap's separate complete audit.
The separately reviewed adapter harness is bound through the exact source and full
inventory; unrelated executable changes remain refused. A controller candidate's
bootstrap result is validation evidence, not a self-issued trust or merge grant.

Use the supported decoded GitHub job-log connector to retrieve retained byte records;
verify run/attempt/job/source, recover with the existing codec and inspect real PNGs.
See [hosted acceptance](NATIVE-HOSTED-ACCEPTANCE.md) for allocations, identity and
composition requirements, honest platform/fixture limits and recovery commands.

## Optional Windows Docker tooling

The optional [browser adapter](reference/docker-browser-tooling.md) stages an
exact selected commit for browser tests. The separate optional
[Linux builder](reference/docker-linux-build.md) uses the same owned Windows
transport for Ubuntu 22.04 checks and explicit unsigned packaging. Both retain
native Windows development as the primary route.

[#2006](https://github.com/boburning/portcove/issues/2006) records delivered browser
qualification. [#2007](https://github.com/boburning/portcove/issues/2007) separately
owns builder and per-format packaging acceptance. Docker is optional for both.

### Development dependency security

Use `just security` for the development regression decision and `just deny` for
raw scanner status. `just audit` includes the scanner and development decision;
no special risk flag is required. The known GLib error stays visible and remains
a raw failed scan. Release expiry, tags, inventories and native source review
belong exclusively to Linux release authorization; see [QUALITY](QUALITY.md).

Portcove builds SQLite from the `libsqlite3-sys` source selected by `Cargo.lock`
through rusqlite's `bundled` feature. Review the effective amalgamation when
updating either crate. Keep the Windows canonical-path WAL fix and the
[RUSTSEC-2026-0459](https://rustsec.org/advisories/RUSTSEC-2026-0459.html) fix
in SQLite 3.54.0 or later, along with checked unsigned conversions and the
connection limits used by Core.

## Cloud agent sessions

Disposable Linux x86_64 cloud containers, such as Claude Code cloud sessions,
provision with `bash scripts/bootstrap-cloud-session.sh` from the checkout. It
carries no versions of its own: Node comes from `.node-version` and the official
`SHASUMS256.txt`, pnpm from `packageManager`, Rust from `rust-toolchain.toml`,
required prebuilt Rust tools from `.github/quality-tools.json` checked against the
install-action manifests at the digest CI reviews, Aqua from
`.config/tool-bootstrap.json`, and remaining work from the existing bootstrap,
browser and Linux desktop prerequisite commands. A cloud environment's setup
script should only call it, so Renovate proposals never leave the environment
behind. Each step reports separately, and the script exits 1 if any step failed;
because the known limits below fail their steps, the setup script should report
that status instead of stopping session start.

A container starts with an empty `~/.portcove/resources` domain. When no
`config.json` exists, the bootstrap runs the existing `retire-legacy-entrypoints`
cutover, which verifies an empty domain before selecting coordinated admission.
It never changes an existing configuration. Without it, every capacity-aware
command waits for the full admission budget and then fails.

The environment must allow `cdn.playwright.dev` and
`playwright.download.prss.microsoft.com` for the pinned Chromium shell; package
registries, `nodejs.org`, `raw.githubusercontent.com` and GitHub release downloads
are otherwise sufficient. `browser:bootstrap` stops after a finite deadline and
names those hosts instead of waiting silently. Browser tests honor an inherited
`PLAYWRIGHT_BROWSERS_PATH`; an image that presets it to its own browsers must
point it at the checkout's `work/browser-cache` in the environment settings, or
browser projects look for a revision that the bootstrap did not install there.
The bootstrap also installs the PowerShell version and SHA-256 pinned in
`tools/containers/build/Dockerfile` and fetches complete Git history for a shallow
clone.

Release and native fixtures deliberately refuse root, Node processes that trust
an egress proxy's injected CA settings (`NODE_OPTIONS=--use-openssl-ca`,
`NODE_EXTRA_CA_CERTS`, `SSL_CERT_FILE`), inputs another user can write, and
fixture commits altered by a global commit-signing configuration. Run offline
Node and repository-tool validation as `bash scripts/cloud-test.sh <command>`.
It refreshes a private copy of the working tree owned by the unprivileged
`portcove-test` identity, which the bootstrap creates with its own resource
domain and a neutral Git identity, and runs the command there with a minimal
environment. It changes no fixture, policy or checkout permission. The command
has no network or proxy access and shares installed dependencies and the browser
cache read-only. The identity cannot traverse `/root`, so the bootstrap moves
rustup's home and the Cargo `bin` directory to root-owned `/opt/portcove-rust`,
leaving symlinks at the original paths; the wrapper runs offline `cargo`
commands from there with its own `CARGO_HOME` and cannot change the toolchain.
Fixtures that run `corepack pnpm` need the pinned pnpm and its native binary, so
the bootstrap fetches them once into the identity's own caches, giving it only a
copy of the trusted CA bundle. Run builds and networked commands directly.

Known cloud limits remain visible in `just doctor`:

- Ruff and actionlint need GitHub artifact attestation through the upstream
  attestation API. Sessions whose GitHub access is limited to this repository
  cannot reach that API, so Aqua refuses them; ShellCheck installs normally.
  Checksum-only Aqua installation is not offered: their lint runs in hosted CI.
  The bootstrap accepts only that exact refusal and reports it.
- GitHub GraphQL is unavailable in Claude Code sessions. Dispatch
  `roadmap-command.yml` through the REST workflow-dispatch API instead: it runs one
  allowlisted `roadmap.mts` command from the reviewed default branch with the
  Roadmap credential, for the repository owner only. Pass `command` and
  `arguments` as a JSON array of strings, then read the run log. Reads and
  single-item edits (`capture-port`, `capture-feature`, `normalize-port`,
  `promote`, `set`, `move`) are allowed; bulk, structural and file-producing
  commands and options stay local. Output files under `work/roadmap-*` are kept as
  a run artifact. The owner gate is advisory like other workflows' gates, because
  a writer can dispatch a modified workflow from another branch; storing
  `PORTCOVE_ROADMAP_TOKEN` in an environment limited to `main` with required
  reviewers makes it a hard boundary. Guarded merges reconstruct closing
  relationships over REST (see the connector delivery route above): the live
  `pr-delivery.mts` helper falls back automatically, and connector callers
  collect `rest-timeline` observations for `prepare-merge`/`verify-merge`. A PR
  with a manual Development link still needs a GraphQL-capable session.
- The session's HTTPS proxy supplies its GitHub credential, so a direct
  connection fails with `401 Bad credentials`. Node's `fetch` ignores
  `HTTPS_PROXY` unless `NODE_USE_ENV_PROXY=1`, which a session cannot set on its
  environment. Delivery helpers (`pr-delivery.mts`, `github-body.mts`) therefore
  create their GitHub client with `environmentProxy: true`, which enables Node's
  built-in proxy support when a proxy variable is present (`NO_PROXY` still
  applies) and records `NODE_USE_ENV_PROXY=1` for the process. Release clients
  never opt in, and release direct-transport guards refuse in a process that
  has.
- The daily discovery runner requires an interactive TTY and GraphQL; run it
  locally.
- Windows targets run on hosted runners. Pull request CI runs the
  diff-selected fast Windows jobs, including the Windows helper contracts,
  which only run there. For the qualification-mode Windows jobs on a pushed
  branch, dispatch `qualification.yml` on that branch through the REST
  workflow-dispatch API (`POST
  /repos/{owner}/{repo}/actions/workflows/qualification.yml/dispatches` with
  `{"ref": "BRANCH"}`) or the connector's workflow-run tool; it calls `ci.yml`
  with `force_qualification: true`. Follow the
  [manually requested qualification](CONTRIBUTION-CONVENTIONS.md#review-and-merge)
  order, then read the run's jobs and logs over REST. Explicit native Windows
  acceptance remains the separate `portcove-desktop-verification` route. Local
  feedback stays optional.

The storage preflight's default floor is 5 GiB; it gates starting a command, not
the space a build then needs. On 2026-11-09 a cloud
`cargo test --workspace --locked --no-run` from an empty `target` used about 18 GB
of about 26 GB free, so a cold build on a nearly full disk can still run out of
space after it starts. An earlier 20 GiB default matched that cold build but
refused every later incremental run once `target` existed, so the Portcove cloud
environment already set `PORTCOVE_MIN_FREE_GIB=6`. New runs start while at least
the floor is free, and a run can use more after it starts. Browser projects retain raw traces under
`work/bt` even after passing runs, and a complete browser run can write over
10 GiB there. After confirming that the owning test process has exited and no
failure evidence is needed, remove only that run's own `work/bt/run-*`
directory. Reclaim build output through
[checked cleanup](DEVELOPMENT-STORAGE.md#clean-up-verified-disposable-content):
`just prune-incremental` first, or `just clean-build` once no build or editor
process uses `target`. Prefer these over lowering the floor further or deleting
evidence.

## Shared local resources

Capacity and desktop exclusivity are separate. Participating same-user commands
share `~/.portcove/resources`, independent of worktree, branch, tool version,
`PORTCOVE_SHARED_TOOL_CACHE` and XDG cache overrides. Defaults admit two estimated
units: Rust, browser and analysis phases use one each; container preparation and
execution use both. These are conservative admission weights, not CPU/RAM
reservations. Cargo compilation uses at most two jobs; existing nextest limits
remain; unit projects use two workers and browser projects use four. Git bundle preparation
uses two pack threads. Preserve headroom for unrelated programs.

`config.json` in that domain accepts `slots` (1..8, default 2), `waitMs`
(0..3600000, default 900000), absolute `legacyRoots` for additional known shared
tool-cache roots, and `legacyMode` (`pending` or `coordinated`). Do not edit the
mode during active work. Lowering capacity does not erase existing reservations.
The guard queues with operation/worktree diagnostics, keeps queue duration
separate from execution, and times out admission with exit 75. Cancellation is
130/143. Neither means a completed test. Execution budgets begin after admission;
outer callers must allow the bounded queue as well as setup and execution.

Each local source-bound checkout scan has a 30-second default budget. Under
measured filesystem pressure, a local caller can set
`PORTCOVE_RESOURCE_SOURCE_SCAN_TIMEOUT_SECONDS` to an integer from 30 through
480 for one command. During portable-game qualification on Linux, a complete
checkout scan under disk contention took 338 seconds. Git commands took
2.4 seconds of that time. The override applies separately to the full
before-admission and after-admission scans. Allow both scans, the existing
queue wait, setup and execution in the outer command budget. The override
leaves the queue and execution budgets unchanged. A scan timeout prevents
payload launch. After admission, the guard releases the reservation through
the existing custody checks.

The initial `pending` mode admits no new heavy payload: requests wait boundedly
while older work finishes. An unmodified PID-only native guard cannot safely
represent independent supervised descendants or remote-engine work. Coordinate a
finite checkpoint with existing local writers, finish legacy heavy/native/container
work and resolve unknown retained records. Then run
`node scripts/resource-command.mts retire-legacy-entrypoints` from an updated
checkout. This owner-authorized operation holds the legacy guards, checks the
drained capacity domain, retains a migration receipt and atomically selects
`coordinated` mode. Queued requests re-read mode. After cutover, retire all
unmodified legacy entrypoints: a passive legacy scan cannot protect against an
unsupported old command starting later. There is no live rollback or cleanup
override; any return to old tools requires another drained transition.

Rust target directories and mutable frontend outputs use physical-path exclusive
reservations alongside capacity. Distinct worktrees can execute together; the
same frontend output cannot be built/restored/tested concurrently. Nested commands
reuse verified ownership. An upgrade requiring more slots or another output must
be declared at the outer phase and fails rather than deadlocking. Native journeys
retain a separate host desktop lock with process creation identity and a legacy
compatibility record. Unknown/PID-only orphan ownership is retained for positive
quiescence investigation, never reclaimed merely by age or PID absence.

Linux snapshot restoration and reboot have one bounded automatic recovery rule:
the current process and recorded owner/child must carry valid Linux kernel boot
identities, and both recorded processes must belong to the same previous boot.
For a local `unix-watchdog` child without a foreign tree contract, a different
current boot proves those local processes cannot survive, so normal token-checked
admission can reclaim the reservation even without the old cleanup receipt.
This applies to host-local resource state, not shared coordination across live
machines. External custody, mixed/malformed identities, legacy child containment,
unavailable current identity and same-boot missing receipts remain fail closed.
Snapshot setup should use the ordinary guarded bootstrap; it must not delete
resource records or reset the coordination root on startup.

The supported frontend, native-build, native-verification and container routes
reuse the existing process supervisor and descendant cleanup. On Windows/Linux,
heavy frontend and host bundle preparation therefore need the pinned Rust compiler
for the small cached supervisor; frontend profile setup/doctor includes it.
Formatting, explicit-file lint, pure Node contracts, Git/API reads, editing and
review do not acquire capacity or provision Rust, browsers or Docker. No validation
command implicitly installs a missing compiler. `desktop:build` resolves the
pinned Tauri adapter and declares Rust/frontend output ownership. Interactive
`desktop:dev` remains a long-lived third-party watcher: its idle lifetime is not a
finite admitted phase. Do not overlap its compilation/output mutation with finite
commands in that checkout; use a separate worktree and the native session rules.
Raw Cargo/Vitest/Tauri commands and independently launched WSL jobs do not gain
universal host enforcement. Windows-driven WSL verification participates through
its host guard. Other WSL commands can select the optional Windows-host bridge
below; separate users and kernels retain separate process identities.

Docker browser and builder adapters reserve host capacity before expensive image,
dependency and bundle preparation, retain it through exact labelled container
quiescence, and keep guest limits/isolation. The guest receives only a participation
flag, never host coordination paths/tokens or mounts. Preparation and runtime are
measured separately from queue time; image inventory is refreshed after admission.
Recovery retains custody across host exit, uses the exact build name's completed
Buildx history or the stopped labelled container, and records the release decision
before removing individual slots. Interrupted cleanup can resume without touching
a successor's token. Uncertain/missing engine evidence retains capacity and the
run's `host.json`; use the adapter's existing `export --run UUID` recovery command.
A budget refusal before dispatched work releases immediately. Successful package
construction remains distinct from installed/native GUI qualification.

Source custody is checked again after waiting using the existing provenance
primitive. A changed candidate is refused before payload launch; reusable local
receipts also verify source after execution. Hosted CI does not consult this local
domain and retains its runner limits and containment. Optional local audit/Fallow
feedback, required hosted contexts, review, artifact reuse and explicit native or
release acceptance retain the current [quality contract](QUALITY.md).

The maintained private-X11 adapter acquires host capacity before entering its
PID namespaces. Only its explicitly delegated native token crosses that boundary;
host capacity records and process tokens do not. The existing guest participation
marker also covers this owned private namespace/Windows-driven WSL route, where
PID remapping prevents parent-identity observation. The outer owner retains
capacity and native custody until the maintained namespace join proves quiescence.
Arbitrary independently started WSL/native processes remain outside this contract.

Repository bootstrap scripts also enter the existing resource executor before
checkout dependency installation and Cargo tool builds, reserve the checkout's
mutable outputs and the actual shared tool-cache location, and verify inherited
ownership before nesting. Setups sharing that writable cache cannot race pinned
tool receipts or shims; ordinary builds/tests need no cache mutation reservation. Hosted/guest
setup keeps its existing runner context. The pinned Rust compiler and platform
linker needed to build the supervisor are explicit initial host prerequisites;
setup disables Rustup auto-install for that guard. On a new host, install Rustup
and the pinned compiler (`rustup toolchain install` with the repository channel
and minimal profile) plus the existing platform linker first, then perform the
resource handover and requested bootstrap. This initial third-party toolchain
installation is outside Portcove admission. Normal guarded validation never
provisions it implicitly. Cold worktree dependencies remain independently owned;
sharing the download/tool cache does not share generated `node_modules`.

Capacity queues probe at five-second intervals by default. A bounded process-identity
probe failure keeps work queued within the same admission deadline; it never proves
availability or starts a payload. Queue and execution failures remain distinct.

### Windows-host coordination for WSL

An optional machine configuration forwards participating WSL admission to the
existing Windows capacity pool. Both configurations select one slot for one
heavy payload across the participating host. Other machines retain their defaults.
No drive letter, username, distribution name or scratch location is a repository
default. An unconfigured contributor keeps the existing two-slot defaults and
ordinary Node contract route; this extension adds no setup requirement to it.
Linux retains a local proxy lease for native identity, nested ownership and output
checks; Windows retains external custody until Linux cleanup is proven.
The Linux adapter checks the privacy of its temporary custody directory before
requesting Windows capacity. If the temporary filesystem cannot enforce
owner-only access, use a Linux-backed temporary directory and try again.

The Linux hostBridge configuration identifies the Windows Node executable and
entry script, Linux Node/probe paths, distribution/user and closureSha256. Stage
the bridge, observation module, static import closure and required tool-pin files
with the existing module-closure reader. The bridge-manifest.json binds format 1,
the exact runtime version and each relative file path and sha256. All bounded,
regular module bytes are verified before evaluation. Retain each content-addressed
snapshot for the lifetime of its external records; recovery uses its original
verifier rather than a mutable worktree.

The exact Linux supervisor is registered before the host ACK permits the original
payload gate to open. Release independently checks supervisor exit, cleanup
receipt and directory identity. Connection loss or uncertain cleanup retains
custody. If the guard cannot confirm cleanup, it closes its bridge connection
and exits while retaining both reservations and their original evidence. While
admission is pending, input EOF or error aborts acquisition while
preserving buffered protocol bytes. A lease that resolves despite cancellation
retains external custody; connection loss never authorizes its release.
The host bounds queued raw bytes to 32 KiB; UTF-8 decoding stays inside the
message parser so stream lengths retain byte units.
Windows process-identity inspection retains a finite 15-second harness
budget under host I/O load. Native Windows first checks existence with signal0,
which sends no signal: only ESRCH returns absent without CIM. A possibly live
process, permissions error or uncertain result still requires the exact CIM
creation identity. This does not prove descendant or external-work cleanup;
their existing custody checks remain required. Host release allows 65 seconds for its bounded
remote cleanup probe and identity checks. Timeouts retain custody. The host adapter's --recover action consumes the original reference and
invocation before using existing external-capacity recovery. Prelaunch recovery
requires an explicit completion marker. If registration is missing after launch,
recovery requires positive Linux supervisor cleanup from the original pinned
verifier, exit of the original Linux owner, and unchanged custody. The Windows
reservation is released only after its original owner and lease are rechecked.

Prepare the scoped [scratch profiles](DEVELOPMENT-STORAGE.md#machine-scratch-profiles),
then run from the updated WSL checkout:

    node scripts/resource-command.mts adopt-windows-host /absolute/prepared-bridge.json

Adoption holds all predecessor slots in both domains, verifies the inherited
reservations, saves configuration/profile preimages in both migrations directories,
selects pending during writes and reads back every result. Linux workspace scopes
come from registered worktrees; the prepared Windows profile names its scopes
explicitly. Repeating unchanged adoption performs no configuration writes.
Ordinary failures restore unchanged preimages while reservations remain held.
Crashes or concurrent changes retain pending state and receipts. After proving
the original external operation stopped, recover its original adoption/rollback
receipt:

    node scripts/resource-command.mts recover-windows-host /absolute/original-host-domain.json

Only an all-slot maintenance request bound to both domains' original receipt
digests can enter pending domains. Recovery restores exact predecessor bytes from
recognized previous, next or staged-pending values; foreign changes remain
untouched and block recovery. A retained live/unknown lease still blocks this
request. Never toggle mode or delete records merely to unblock work.

For an intentional rollback from a settled adopted configuration:

    node scripts/resource-command.mts rollback-windows-host /absolute/original-host-domain.json

Rollback binds the applied original receipt and current preimages to the same
all-slot boundary. It restores configuration and profiles without removing scratch
contents or controller snapshots. Retire old entrypoints at a verified checkpoint.
Older strict readers refuse hostBridge, but old unguarded Node suites and arbitrary
third-party commands remain outside coverage until updated or retired.

The existing Node suite registry's optional localResourceProfile value analysis
marks fixture-heavy families. Maintained storage/local-check execution guards
them only when the user's resource configuration explicitly enables nodeSuites.
For that opt-in, the maintained execution path guards
matching selections, conservatively guards unknown selections, and reserves the
checkout, Cargo target and shared tool cache before nesting. Known cheap selections
keep their cheap route; hosted arguments and authority remain unchanged.

    just resource-status --sample-seconds 30 --json

This retains bounded Linux pressure/disk/process counters and the configured
Windows pool/counter observation. Plain output includes an I/O summary. Process
counters are cumulative and may include waited-for children; they are not rates
or current-hotspot proof. Inaccessible or unregistered work remains unobserved;
missing records never establish machine idle. Windows passive status uses one
bounded snapshot of process creation identities for the slot and queue records.
A failed snapshot reports observation unavailable. Resource admission still
checks live ownership through the existing guard.
