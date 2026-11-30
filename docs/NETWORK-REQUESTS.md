# Outbound requests

This is the maintained inventory of every network request the shipped Portcove
application makes or hands to another program. [Privacy](PRIVACY.md) explains
the same facts to players. The [ownership map](ARCHITECTURE.md#find-the-owning-boundary)
still decides who owns each behavior: Core owns game, catalog, provider and
artwork requests; Tauri owns application updates, the WebView and browser
handoffs; the React frontend makes no direct network requests.

Portcove has no analytics, behavioral events, remote logging, crash uploader or
persistent player or device identifier. Every request below exists to perform a
function the player uses. None of them is a telemetry channel, and none may
become one.

## Rules every request follows

These apply to every row unless the row says otherwise.

- **Purpose-bound payloads.** A request carries only what its function needs:
  a fixed or validated URL, the protocol headers its client sets, and, where
  stated, a credential for that one service. Original game files, saves, local
  paths, library inventories, installed-game lists, local diagnostic text and
  identifiers of the device or installation are forbidden in every request.
  The explicit support-sharing routes below are the only requests that carry
  player-reviewed text.
- **Destinations come from trust contracts, not lists of games.** Each
  destination is fixed in code, derived from a provider adapter's own host rule,
  or admitted by the signed catalog's publisher policy. A new port inherits its
  route's rule; no per-game hostname is written here.
- **Credentials are scoped.** A credential is attached only to the origin it
  belongs to: the GitHub token to `api.github.com` (same-origin check in
  `GithubReleaseProvider::metadata_headers`), the player's SteamGridDB key to
  the SteamGridDB API. Image and download hosts receive no credential and no
  cookie. Clients keep no cookie store.
- **Ordinary request metadata exists.** Every request reveals the device's IP
  address and the time to the server, and most clients send a `User-Agent` of
  `Portcove/<version>` or a fixed protocol name. These are not identifiers that
  Portcove creates or stores.
- **Transport security is unchanged.** HTTPS only, with each client's existing
  redirect, timeout, size and resume rules.

## Inventory

`Auto` means Portcove starts the request without a click; each automatic path
has a Settings control. `User` means it follows an explicit player action.

### Application and catalog

| Path                                    | Owner and implementation                                                                                                                                                                     | Purpose and trigger                                                                                                    | Destination rule                                                                                                                                             | Sent                                                                                                                       | Auth                                               | Control or disclosure                                                    | Evidence                                                         |
| --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------- | ------------------------------------------------------------------------ | ---------------------------------------------------------------- |
| Application update feed and download    | Tauri, `apps/desktop/src-tauri/src/application_update.rs`                                                                                                                                    | Auto: 60 seconds after launch, then every 6 hours, when automatic checks are on; User: check now, download and restart | The two fixed feeds in `application_update.rs`; the download URL inside the signed feed                                                                      | GET; updater plugin `User-Agent`                                                                                           | None                                               | Settings, application updates; [updater trust](UPDATER-TRUST.md)         | Updater trust tests; signature verification before install       |
| Official definition and listing refresh | Core, `crates/portcove-core/src/definition_repository.rs` (`DefinitionHttpsTransport`), `official_catalog_setup.rs`                                                                          | Auto: at startup, on reconnect and about daily when automatic catalog updates are on; User: Refresh                    | The appointed metadata and target bases compiled into `official-definition-source.json`; a caller-supplied base is still verified against the installed root | GET of signed TUF metadata and targets; `User-Agent: Portcove definition repository/1`; no referer                         | None                                               | Settings, catalog updates; [definition delivery](DEFINITION-DELIVERY.md) | Definition refresh and authority tests                           |
| Signed catalog format 1                 | Core, `crates/portcove-core/src/catalog_update.rs`                                                                                                                                           | User: plan or apply a catalog update                                                                                   | The HTTPS URL the player or CLI supplies; signature decides trust                                                                                            | GET; `User-Agent: Portcove signed catalog/1`                                                                               | None                                               | [Signed catalog](SIGNED-CATALOG.md)                                      | Catalog update tests                                             |
| Release discovery and update checks     | Core, `crates/portcove-core/src/release.rs` (`GithubReleaseProvider`), `crates/portcove-core/src/gitlab.rs`, `crates/portcove-core/src/reviewed_forge.rs`                                    | Auto: installed-game update checks at startup, on reconnect and every 4 hours, when on; User: install, prepare, check  | The forge repository named by the signed catalog entry for that port, through the forge API origin                                                           | GET of repository, release and tag metadata; conditional headers; `x-github-api-version`; `User-Agent: Portcove/<version>` | GitHub token when signed in, `api.github.com` only | Settings, installed-game updates; GitHub sign-in in Settings             | `tokens_are_not_sent_to_release_asset_origins`; rate-limit tests |
| Game package downloads                  | Core, `crates/portcove-core/src/install.rs`, `crates/portcove-core/src/release/catalog_download.rs`, `crates/portcove-core/src/gitlab/catalog_download.rs`, `definition_publisher_policy.rs` | User: install, update, prepare, download a catalog package                                                             | Asset hosts admitted by the publisher policy (`artifact_hosts`) and the forge's own release-asset redirects; public DNS only for reviewed forges             | GET, optional `Range`/`If-Range` to resume                                                                                 | None on asset hosts                                | Install and update reviews                                               | Install transfer, redirect and publisher-policy tests            |
| PSX toolchain artifacts                 | Core, `crates/portcove-core/src/psx_tool_artifacts.rs`                                                                                                                                       | User: prepare a PSX build                                                                                              | The fixed release URL with pinned SHA-256 and size                                                                                                           | GET                                                                                                                        | None                                               | Preparation review                                                       | PSX artifact tests                                               |

### Artwork and media

| Path                                  | Owner and implementation                                         | Purpose and trigger                                      | Destination rule                                                                                        | Sent                                               | Auth                                   | Control or disclosure                                   | Evidence                                                     |
| ------------------------------------- | ---------------------------------------------------------------- | -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- | -------------------------------------------------- | -------------------------------------- | ------------------------------------------------------- | ------------------------------------------------------------ |
| Game covers                           | Core, `crates/portcove-core/src/artwork.rs` (`igdb_http_client`) | Auto: when a cover without a cached copy becomes visible | `images.igdb.com` image paths from the signed listing                                                   | GET; no `User-Agent`; no redirects                 | None                                   | **Download artwork from the internet** in Settings      | Artwork cache tests                                          |
| Catalog media                         | Core, `crates/portcove-core/src/catalog_media.rs`                | Auto: when a catalog image becomes visible               | `fetch_url`: commit-pinned `raw.githubusercontent.com`, `images.igdb.com`, `upload.wikimedia.org` paths | GET; no query; digest-verified                     | None                                   | Same setting                                            | `catalog_media` tests                                        |
| Mod thumbnails                        | Core, `crates/portcove-core/src/provider_artwork.rs`             | Auto: when a mod card becomes visible in an active view  | `artwork_hosts`: each provider adapter's own image-host constant (GameBanana, Thunderstore, JakMods)    | GET of the provider's URL, unchanged; no redirects | None                                   | Same setting                                            | `provider_artwork` tests; `ProviderArtwork.browser.test.tsx` |
| SteamGridDB search, preview, download | Core, `crates/portcove-core/src/artwork/steamgriddb.rs`          | User: search for or choose artwork                       | `www.steamgriddb.com/api/v2` for API calls; `cdn2.steamgriddb.com` for images                           | Search terms the player typed; GET for images      | Player's own key, SteamGridDB API only | SteamGridDB settings; the search is the explicit action | SteamGridDB tests                                            |

The artwork setting is enforced once, in the Desktop adapter
(`artwork_thumbnail_at_generation` in `apps/desktop/src-tauri/src/artwork.rs`):
every thumbnail command reads the cache first and asks Core to download only
when the host preference allows it. Turning it off keeps cached artwork visible.
Changing a view between Covers and Rows does not change networking; both show
thumbnails through the same native path.

### Mods

| Path                                 | Owner and implementation                                                                                                                           | Purpose and trigger                                                                                                | Destination rule                                                                                                                                                                                                                              | Sent                                                                                                  | Auth | Control or disclosure                          | Evidence              |
| ------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- | ---- | ---------------------------------------------- | --------------------- |
| Provider browse, search and download | Core, `crates/portcove-core/src/provider_http.rs` (`ProviderHttp`), with GameBanana, Thunderstore, JakMods, Quaddicted, GitHub and GitLab adapters | User: open a mod browser, search, review or install; Auto: provider updates for setups the player marked automatic | `on_provider_site`: HTTPS on the provider's own site or its subdomains (Thunderstore listing chunks come from `ccdn.thunderstore.io`, which also serves its images); download redirects only to the same site or GitHub release-asset storage | Search text the player typed, provider project and file identifiers; `User-Agent: Portcove/<version>` | None | Mod setup reviews; automatic updates per setup | `provider_http` tests |

### Accounts and support sharing

| Path                                        | Owner and implementation                                                                                                         | Purpose and trigger                                                                                                         | Destination rule                                                                        | Sent                                                                                        | Auth                                               | Control or disclosure                                        | Evidence                                                                        |
| ------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | -------------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------------------------------- |
| GitHub sign-in status and request allowance | Core, `crates/portcove-core/src/release.rs` (`GithubReleaseProvider`), read from `use-github-auth.ts` and `use-update-center.ts` | Auto: when Portcove opens, when update or GitHub settings views refresh, and when the report dialog opens (to offer Submit) | Fixed `api.github.com/rate_limit` when signed out, `api.github.com/user` when signed in | GET; `x-github-api-version`; `User-Agent: Portcove/<version>`                               | GitHub token when signed in, `api.github.com` only | GitHub settings show the account and remaining allowance     | Observed on Linux and Windows at startup (#9509)                                |
| GitHub sign-in (device flow)                | Core, `crates/portcove-core/src/release.rs` (`device_post`), `auth.rs`                                                           | User: sign in                                                                                                               | Fixed `github.com/login/device/code` and `/login/oauth/access_token`                    | The public client ID and the device code GitHub issued                                      | Produces the token kept in the OS credential store | GitHub settings                                              | Auth tests                                                                      |
| Report: open on GitHub                      | Core text, `crates/portcove-core/src/bug_report.rs` (`report_link`); Tauri opens it                                              | User: Open on GitHub, after preview                                                                                         | Fixed `github.com/boburning/portcove/issues/new` with a fixed template                  | The player-reviewed, re-redacted field text in the URL query, sent by the browser to GitHub | The player's browser session, not Portcove's       | Report dialog text                                           | `browser_prefill_and_direct_submission_carry_only_the_redacted_review`          |
| Report: submit                              | Core, `bug_report.rs` (`report_issue`) and `release.rs` (`submit_report`)                                                        | User: Submit as the signed-in account                                                                                       | Fixed `api.github.com/repos/boburning/portcove/issues`                                  | Title, body and `needs-triage` label from the player-reviewed, re-redacted text             | GitHub token, `api.github.com` only                | Report dialog names the account and says the issue is public | Same test; `submitted_reports_post_core_text_to_portcove_with_the_stored_token` |

Preparing, editing, cancelling and copying a report send nothing. A support
report (ZIP) is written to a local folder and never uploaded; the player decides
whether to share it.

### Browser and system handoffs

Desktop opens links in the system browser through `open_host_target` only after
validation (`validate_external_url` in `apps/desktop/src-tauri/src/lib.rs`, plus
the reviewed-resource checks in Core). Portcove sends nothing itself; the browser
requests the page. Handoffs are created in `apps/desktop/src-tauri/src/lib.rs`,
`apps/desktop/src-tauri/src/bug_report.rs`,
`apps/desktop/src-tauri/src/catalog_download.rs` and
`apps/desktop/src-tauri/src/mod_setup_commands.rs`. The same function also opens
local folders in the file manager. The CLI's `open_cli_directory` in
`crates/portcove-cli/src/main.rs` opens only a local folder and makes no request.

### Renderer

The WebView loads only bundled application files. Its Content Security Policy in
`apps/desktop/src-tauri/tauri.conf.json` allows `connect-src` to the IPC bridge
only and `img-src` to the application, the asset protocol and `data:` URLs.
There is no remote image, script, style, font or connection permission, and the
frontend has no `fetch`, WebSocket or beacon call to a remote host. Every remote
image is fetched natively and handed over as a data URL.

### Platform and runtime traffic outside Portcove's control

| Platform | What Portcove sets                                                                                                                                                                                                                                                                                                                                                                  | What remains                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Windows  | Every WebView2 environment is created with `IsCustomCrashReportingEnabled = true` (`apps/desktop/src-tauri/src/webview_environment.rs`), so WebView2 does not send its crash reports to Microsoft. The option exists in every runtime Portcove accepts (`minimumWebview2Version` in `tauri.conf.json` is far above the runtime that introduced `ICoreWebView2EnvironmentOptions3`). | Microsoft's required WebView2 diagnostic data under the Windows diagnostic-data setting, WebView2 runtime updates through Microsoft Edge Update, the installer's WebView2 bootstrapper download, SmartScreen and other operating-system services. The WebView2 runtime also contacts Microsoft services on its own while the window is open; with WebView2 158 the #9509 capture (2026-11-30) included `config.edge.skype.com`, `edge.microsoft.com`, `substrate.office.com` and `graph.microsoft.com`, from its browser and network-service processes, not from the renderer. |
| Linux    | Nothing extra; WebKitGTK has no crash-report upload of its own.                                                                                                                                                                                                                                                                                                                     | Distribution crash handlers and system services.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| macOS    | Nothing extra.                                                                                                                                                                                                                                                                                                                                                                      | System crash reporting under the macOS analytics setting.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |

Games, installers, mods and launchers that Portcove starts are separate programs
with their own network behavior.

### Not part of the application

CI, release, maintenance and discovery tooling (`scripts/`, `.github/workflows/`,
`crates/portcove-release-tools`) make maintainer requests to GitHub, package
registries and upstream projects. They are never shipped to players, collect no
player data, and the [maintenance store](MAINTENANCE-STORE.md) has no player
ingestion path.

## Keeping this inventory true

Two checks run in required CI:

- `outbound_inventory` in `apps/desktop/src-tauri/src/outbound_inventory.rs`
  fails when a shipped Rust file constructs an HTTP client or opens a browser
  handoff without being cited here, when a shipped crate adds an HTTP client
  dependency, when `Cargo.lock` gains a known analytics, telemetry, crash-report
  or remote-logging package, or when the CSP or capabilities grant the WebView a
  remote origin.
- `apps/desktop/src/privacy-boundary.test.ts` fails when the shipped frontend
  adds such a package or a direct remote request.

The package lists help review; they do not prove the absence of telemetry. A
new request path is reviewed against the rules above and added to the
inventory in the same change.

## Native observation

Configuration and unit evidence establish intent. Observed traffic is recorded
separately on [#9509](https://github.com/boburning/portcove/issues/9509) with the
platform, build, capture method, process attribution, duration and what payload
visibility the method allowed. A quiet short capture does not show that delayed
or crash-triggered requests are absent.
