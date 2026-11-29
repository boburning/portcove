import { readFileSync } from "node:fs";
import { isRecord } from "./runtime-values.mts";

interface DesktopScenario {
  operation_routes?: readonly { operation: string; runtime_kind?: string }[];
  id: string;
  description: string;
  runnable: boolean;
  prerequisites: readonly string[];
  dependencies: readonly string[];
  host_resources: readonly string[];
  source: string;
  qualification_only?: boolean;
  platforms?: readonly NodeJS.Platform[];
  reason?: string;
  cycle_option?: "restart-cycles" | "reload-cycles";
}

const nativeResources = ["native-desktop", "keyboard-pointer"];
export const hostPublicationScenarios = [
  "native-host-publication-recovery",
  "native-library-recovery-interruption",
] as const;

export function usesHostPublicationHarness(scenarios: readonly string[]) {
  return hostPublicationScenarios.some((id) => scenarios.includes(id));
}

// Two finite install waits, source scan, owned game observation and cleanup.
// This explicit MM case does not change product or other scenario deadlines.
export const gameFirstMMHarnessDeadlineMs = 40 * 60_000;

/** Picori can synchronize its generated retained tree twice before game creation. */
export function gameFirstLaunchStartDeadlineMs(portId: string) {
  return portId === "project-picori" ? 3_600_000 : 30_000;
}

function scenario(
  id: string,
  description: string,
  options: Partial<Omit<DesktopScenario, "id" | "description">> = {},
): Readonly<DesktopScenario> {
  return Object.freeze({
    id,
    description,
    runnable: true,
    prerequisites: ["desktop"],
    dependencies: [],
    host_resources: nativeResources,
    source: "desktop-test.mts",
    ...options,
  });
}

export const DESKTOP_SCENARIOS = Object.freeze([
  scenario(
    "native-preliminary-selected-setup",
    "Actual NotRun registration enters bounded setup selection and fresh Core review, then cancels safely.",
    {
      prerequisites: ["desktop", "install-fixture", "owned-fixture"],
      source: "desktop-source-dialog-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-saved-folder-hash-resume",
    "Actual saved hash-limited scan continues and freshly reviews a newly discovered input without registration.",
    {
      prerequisites: ["desktop", "install-fixture", "owned-fixture"],
      source: "desktop-source-dialog-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-preliminary-source-review",
    "Real pinned-validator discovery exposes NotRun and deliberate fresh review without registration.",
    {
      prerequisites: ["desktop", "install-fixture", "owned-fixture"],
      source: "desktop-source-dialog-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-qualification-history",
    "Recorded history and technical disclosure remain scoped and usable in the normal Linux WebView.",
    {
      source: "desktop-qualification-history-test.mts",
      qualification_only: true,
      platforms: ["linux"],
    },
  ),
  scenario(
    "native-large-discovery-setup-review",
    "Native retained pages select twenty eligible games, preserve version choices and cancel without mutation.",
    {
      prerequisites: ["desktop", "install-fixture", "owned-fixture"],
      source: "desktop-setup-batch-test.mts",
      qualification_only: true,
      platforms: ["win32", "linux"],
    },
  ),
  scenario(
    "native-reviewed-discovery-setup-batch",
    "A reviewed native two-game setup batch preserves consent, originals and completed installs across restart.",
    {
      prerequisites: ["desktop", "install-fixture", "owned-fixture"],
      source: "desktop-setup-batch-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-standing-setup-source-return",
    "Native standing consent waits for its original, then normal startup installs once without launching.",
    {
      prerequisites: ["desktop", "install-fixture", "owned-fixture"],
      source: "desktop-standing-setup-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-selected-setup-completion",
    "Discovered synthetic inputs continue through ordinary installation, cancellation, retry and isolated preparation.",
    {
      prerequisites: ["desktop", "install-fixture", "owned-fixture"],
      source: "desktop-selected-setup-completion-test.mts",
      qualification_only: true,
      platforms: ["win32", "linux"],
    },
  ),
  scenario(
    "native-saved-folder-selected-setup",
    "Real saved-folder discovery, guarded registration and selected-port requirements preserve owned inputs.",
    {
      prerequisites: ["desktop", "install-fixture", "owned-fixture"],
      source: "desktop-source-dialog-test.mts",
      qualification_only: true,
      platforms: ["win32", "linux"],
    },
  ),
  scenario(
    "native-external-runtime-review",
    "Private prepared runtime picker, review, registration and non-owning removal preserve player files.",
    {
      operation_routes: [
        { operation: "register_external" },
        { operation: "remove_external", runtime_kind: "external" },
        { operation: "launch", runtime_kind: "external" },
      ],
      prerequisites: ["desktop", "native-dialog", "external-runtime-fixture"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-external-runtime-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-library-recovery-interruption",
    "Interrupt recovery bundle creation and restore at recorded Core boundaries and resume.",
    {
      prerequisites: ["desktop", "owned-fixture", "install-fixture", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-host-publication-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-host-publication-recovery",
    "Instrumented Windows app-only loss at install, restore and whole-library publication boundaries.",
    {
      prerequisites: ["desktop", "owned-fixture", "install-fixture", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-host-publication-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-registered-source-reuse",
    "Real original registration, alternative integration setup and same-content repair preserve saved identities.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-source-reuse-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-real-prepared-runtime",
    "Two reviewed real prepared runtimes use normal Desktop registration, launch and registration-only removal.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-real-runtime-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-startup-preferences-recovery",
    "Malformed saved preferences remain intact until an owned stopped-host repair, then reopen reliably.",
    {
      source: "desktop-bootstrap-recovery-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-normal-package-webview-boundary",
    "Ordinary Windows package enforces effective main-window assets, IPC, CSP, permission and navigation boundaries.",
    { source: "desktop-main-webview-boundary.mts", qualification_only: true },
  ),
  scenario(
    "native-linux-packaged-webview-boundary",
    "Ordinary Linux DEB payload preserves local assets, IPC, CSP and navigation boundaries; package extraction is not installed-system proof.",
    {
      source: "desktop-main-webview-boundary.mts",
      qualification_only: true,
      platforms: ["linux"],
    },
  ),
  scenario(
    "native-linux-webview-origin-boundary",
    "Actual Linux secondary, remote and same-label main contexts enforce IPC authority.",
    {
      source: "desktop-main-webview-boundary.mts",
      prerequisites: ["desktop", "webview-origin-fixture"],
      qualification_only: true,
      platforms: ["linux"],
    },
  ),
  scenario("empty-library", "Native bootstrap uses the isolated empty library."),
  scenario(
    "native-library-switch-recovery",
    "A refused future-library selection preserves the current workspace and permits a healthy saved restart.",
    {
      prerequisites: ["desktop", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-library-switch-recovery-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-startup-library-recovery",
    "Failed saved-library startup supports native cancellation, selection and a durable healthy restart.",
    {
      prerequisites: ["desktop", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-bootstrap-recovery-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-design-system-compatibility",
    "Generated styles, themes, nested portals, dismissal, focus, motion and offline assets work in Tauri.",
    {
      prerequisites: ["desktop", "design-compatibility-fixture"],
      qualification_only: true,
    },
  ),
  scenario("native-error-recovery", "A rejected native operation leaves the application usable."),
  scenario(
    "native-startup-network-diagnostic",
    "Observe one current auth-status response without repeating installation or claiming startup causality.",
    {
      source: "desktop-startup-network-diagnostic.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-library-selection-review",
    "Whole-library selection review stays non-mutating and restores its trigger.",
  ),
  scenario(
    "native-library-browsing-context",
    "A reviewed library generation change restores only its Catalog browsing inputs.",
    { qualification_only: true },
  ),
  scenario(
    "native-catalog-update-dialog",
    "Catalog trust and update management preserves nested dismissal without mutating catalog state.",
    { source: "desktop-catalog-update-test.mts" },
  ),
  scenario("keyboard-layout", "Keyboard focus and compact layout remain usable."),
  scenario(
    "native-interface-size",
    "Production WebView enlargement, narrow layout, modal reset and profile restoration.",
    {
      source: "desktop-interface-size-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-collection-artwork-presentation",
    "Actual listing-only two/four-member collections preserve public thumbnail identity, contained Discover/detail artwork, credits and Back focus.",
    {
      source: "desktop-collection-artwork-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-application-update-preferences",
    "Application update setup consent, focus and corrupt-state recovery remain isolated and explicit.",
  ),
  scenario("appearance-restart", "Appearance preferences survive a real application restart.", {
    cycle_option: "restart-cycles",
  }),
  scenario(
    "native-localization-foundation",
    "The actual Tauri settings journey persists locale, direction, focus and offline assets.",
  ),
  scenario("accessibility", "The native renderer passes the automated accessibility scan.", {
    source: "desktop-review-controls.mts",
  }),
  scenario(
    "native-controller-api-fallback",
    "Declare and observe expected controller API absence/restriction without claiming controller functionality.",
    {
      source: "desktop-controller-test.mts",
      qualification_only: true,
    },
  ),
  scenario("native-controller-large-list", "Injected controller navigation handles a large list.", {
    source: "desktop-controller-test.mts",
  }),
  scenario("native-expanded-navigation-copy", "Expanded navigation copy remains usable.", {
    source: "desktop-accessibility-test.mts",
  }),
  scenario("native-workspace-refresh-recovery", "A failed workspace refresh recovers visibly.", {
    source: "desktop-workspace-refresh-test.mts",
  }),
  scenario(
    "native-external-cli-reconciliation",
    "An open Desktop reconciles actual CLI commits without a synthetic event.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      source: "desktop-workspace-refresh-test.mts",
    },
  ),
  scenario(
    "install-progress-cancellation",
    "A reviewed install can be cancelled during a real streamed download and retried safely.",
    {
      operation_routes: [{ operation: "install" }],
      prerequisites: ["desktop", "install-fixture"],
      source: "desktop-install-test.mts",
    },
  ),
  scenario(
    "install-commit-refresh-recovery",
    "A committed install remains successful when its immediate workspace refresh fails.",
    {
      prerequisites: ["desktop", "install-fixture"],
      source: "desktop-install-test.mts",
    },
  ),
  scenario(
    "native-game-settings-review",
    "A reviewed two-field Game settings change set is saved through native IPC to the exact installed target.",
    {
      prerequisites: ["desktop", "install-fixture", "owned-fixture"],
      source: "desktop-install-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-managed-copy-result",
    "A reviewed managed copy replaces an external registration while preserving its files, retains the exact completion, and opens only that installation without launching.",
    {
      prerequisites: ["desktop", "install-fixture", "owned-fixture"],
      source: "desktop-install-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-update-acquisition-lifecycle",
    "Real immutable transfers coexist with owned Play, fresh exclusive apply/prepare reuse exact archives, the activating update keeps one labelled automatic snapshot shown in history, restore review, rollback and Settings, a real Restore previous version then keeps saves and one labelled rollback snapshot, and retained cancellation is discarded after reviewed uninstall.",
    {
      prerequisites: ["desktop", "install-fixture", "owned-fixture"],
      dependencies: ["install-commit-refresh-recovery"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-install-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-staged-update-composition",
    "A real staged update keeps the installed version playable and activation beside Play at compact and wide sizes.",
    {
      prerequisites: ["desktop", "install-fixture"],
      dependencies: ["install-commit-refresh-recovery"],
      source: "desktop-install-test.mts",
      qualification_only: true,
    },
  ),
  scenario("native-preparation-review-and-play", "Reviewed preparation completes before Play.", {
    operation_routes: [{ operation: "launch", runtime_kind: "managed" }],
    prerequisites: ["desktop", "owned-fixture"],
    source: "desktop-preparation-test.mts",
  }),
  scenario(
    "native-library-layout",
    "Native covers/rows preserve identity, search and profile preference through effective 320/240px reflow.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      source: "desktop-preparation-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-secondary-panel-presentation",
    "Secondary reviews render supplied states in the native WebView with owned DAT and metadata actions.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog"],
      dependencies: ["native-preparation-review-and-play"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-secondary-panels-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-ready-detail-composition",
    "Ready game details keep Play and the information hierarchy visible in both themes at supported window sizes.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      dependencies: ["native-preparation-review-and-play"],
      source: "desktop-preparation-test.mts",
    },
  ),
  scenario(
    "native-game-return-continuity",
    "Returning from an owned game process retains Library search, filter, scroll and Play focus.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      dependencies: ["native-preparation-review-and-play"],
      source: "desktop-preparation-test.mts",
    },
  ),
  scenario("native-game-update-review", "Game update review is non-mutating and restores focus.", {
    operation_routes: [{ operation: "update", runtime_kind: "managed" }],
    // Its offered release comes from the owned install fixture's direct manifest,
    // not the live provider API (#4879).
    prerequisites: ["desktop", "owned-fixture", "install-fixture"],
    source: "desktop-preparation-test.mts",
  }),
  scenario("native-missing-readiness-recovery", "Missing rendered readiness recovers safely.", {
    prerequisites: ["desktop", "owned-fixture"],
    dependencies: ["native-preparation-review-and-play"],
    source: "desktop-readiness-test.mts",
  }),
  scenario("native-retained-contract-repair-state", "Damaged retained state routes to repair.", {
    prerequisites: ["desktop", "owned-fixture"],
    dependencies: ["native-preparation-review-and-play"],
    source: "desktop-preparation-test.mts",
  }),
  scenario(
    "native-preparation-cancellation",
    "Preparation survives renderer restart, excludes a competing CLI target, permits unrelated native verification and settles cancellation authoritatively.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      source: "desktop-preparation-test.mts",
    },
  ),
  scenario(
    "native-direct-preparation-recovery",
    "An actual failed owned preparation opens its affected game from the direct error without repeating work.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      source: "desktop-preparation-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),

  scenario(
    "native-rejected-listener-registration",
    "One live Core preparation survives actual native event registration rejection and a fresh listener owner.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-preparation-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),

  scenario(
    "native-late-listener-disposal",
    "One live Core preparation survives genuine owner remounts and late native listener disposal.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-preparation-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-interrupted-preparation-recovery",
    "Interrupted preparation stays actionable across navigation and renderer restart.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      dependencies: ["native-preparation-cancellation"],
      source: "desktop-preparation-recovery-test.mts",
    },
  ),
  scenario(
    "native-host-interrupted-preparation",
    "Forced Windows host termination preserves originals and a reviewed fresh preparation can finish.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      source: "desktop-preparation-recovery-test.mts",
      qualification_only: true,
    },
  ),
  scenario(
    "native-linux-interrupted-preparation",
    "Private Linux PID namespace teardown during live preparation preserves owned inputs and exposes authoritative recovery.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      source: "desktop-preparation-recovery-test.mts",
      qualification_only: true,
      platforms: ["linux"],
    },
  ),
  scenario(
    "native-closed-preparation-recovery",
    "Ordinary Windows host close during live preparation preserves originals and exposes uncertain recovery safely.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      source: "desktop-preparation-recovery-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-minimized-preparation-continuity",
    "Live Windows preparation completes while minimized and restores authoritative ready state.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      source: "desktop-preparation-recovery-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-update-settings-save-without-execution",
    "Saving update settings does not execute an update.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      dependencies: ["native-preparation-review-and-play"],
      source: "desktop-preparation-test.mts",
    },
  ),
  scenario(
    "native-library-organization-restart",
    "Normal-app collection membership and favorites persist across an owned application restart.",
    {
      platforms: ["win32"],
      prerequisites: ["desktop", "owned-fixture"],
      source: "desktop-preparation-test.mts",
      qualification_only: true,
    },
  ),
  scenario(
    "native-game-first-choice-and-restart",
    "Normal-app game grouping and deliberate implementation choice persist across an owned restart; installation and gameplay remain separate.",
    {
      platforms: ["win32"],
      prerequisites: ["desktop", "owned-fixture"],
      source: "desktop-game-first-test.mts",
      qualification_only: true,
    },
  ),
  scenario(
    "native-game-first-installed-picori",
    "Normal-app source connection, reviewed managed Picori copy, Library launch and restart with explicitly supplied private inputs.",
    {
      platforms: ["win32"],
      prerequisites: ["desktop"],
      source: "desktop-game-first-installed-test.mts",
      qualification_only: true,
    },
  ),
  scenario(
    "native-game-first-installed-mm",
    "Normal-app MM source reuse, two genuine installations, grouped choices and one managed launch with both alternatives retained.",
    {
      platforms: ["win32"],
      prerequisites: ["desktop"],
      source: "desktop-game-first-installed-mm-test.mts",
      qualification_only: true,
    },
  ),
  scenario(
    "native-release-channel-selection-and-restart",
    "Release-channel selection survives renderer restart.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      dependencies: ["native-update-settings-save-without-execution"],
      source: "desktop-preparation-test.mts",
    },
  ),
  scenario(
    "native-backup-delete-focus",
    "Real Windows consent and successful deletion restore remaining-row and parent focus.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-backup-review-test.mts",
      qualification_only: true,
    },
  ),
  scenario(
    "native-reviewed-backup-restore-and-delete",
    "Backup actions require reviewed consent.",
    {
      operation_routes: [
        { operation: "backup_create", runtime_kind: "managed" },
        { operation: "backup_restore", runtime_kind: "managed" },
      ],
      prerequisites: ["desktop", "owned-fixture", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-backup-review-test.mts",
    },
  ),
  scenario(
    "native-reviewed-steam-entry-add-and-remove",
    "Steam entry Add and Remove use the reviewed isolated profile and native consent.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog", "steam-fixture"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-steam-entry-test.mts",
    },
  ),
  scenario(
    "native-reviewed-steam-batch-add",
    "Selected installed games share one reviewed Steam profile write and native consent.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog", "steam-fixture"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-steam-entry-test.mts",
    },
  ),
  scenario(
    "native-source-intake-and-discovery-dialogs",
    "One-off source intake and explicit-folder discovery preserve nested dismissal and source safety.",
    {
      prerequisites: ["desktop", "owned-fixture"],
      dependencies: ["native-preparation-review-and-play"],
      source: "desktop-source-dialog-test.mts",
    },
  ),
  scenario(
    "native-primary-file-pickers",
    "Primary setup action opens the owned game and BIOS pickers and restores focus.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-primary-file-picker-test.mts",
    },
  ),
  scenario(
    "native-reviewed-installed-game-removal",
    "Installed-game removal preserves owned data.",
    {
      operation_routes: [{ operation: "remove_managed", runtime_kind: "managed" }],
      prerequisites: ["desktop", "owned-fixture", "native-dialog"],
      dependencies: [
        "native-preparation-review-and-play",
        "native-reviewed-backup-restore-and-delete",
      ],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-removal-review-test.mts",
    },
  ),
  scenario("native-reviewed-source-reference-removal", "Source removal remains reference-only.", {
    prerequisites: ["desktop", "owned-fixture", "native-dialog"],
    dependencies: ["native-preparation-review-and-play"],
    host_resources: [...nativeResources, "native-dialog"],
    source: "desktop-source-removal-test.mts",
  }),
  scenario("native-reviewed-existing-install-copy", "Existing-install adoption is reviewed.", {
    prerequisites: ["desktop", "owned-fixture", "native-dialog"],
    dependencies: ["native-preparation-review-and-play"],
    host_resources: [...nativeResources, "native-dialog"],
    source: "desktop-adoption-review-test.mts",
  }),
  scenario(
    "native-library-move-invalidates-prior-reviews",
    "Library move, restore, and recovery invalidate stale reviews.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog"],
      dependencies: ["native-preparation-review-and-play", "native-reviewed-existing-install-copy"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-library-handoff-test.mts",
    },
  ),
  scenario("native-contextual-cli-handoff", "The UI exposes CLI context after library handoff.", {
    prerequisites: ["desktop", "owned-fixture"],
    dependencies: ["native-library-move-invalidates-prior-reviews"],
    source: "desktop-cli-handoff-test.mts",
  }),
  scenario(
    "native-library-recovery-bundle",
    "Create, verify and restore an owned recovery bundle before a separate library switch.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      platforms: ["win32", "linux"],
      qualification_only: true,
      source: "desktop-library-handoff-test.mts",
    },
  ),
  scenario(
    "native-local-artwork-picker-and-recovery",
    "Local artwork uses the native picker safely.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog", "install-fixture"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-artwork-test.mts",
    },
  ),
  scenario("native-repeated-library-reload", "Repeated renderer reloads preserve native reads.", {
    cycle_option: "reload-cycles",
    source: "desktop-reload-test.mts",
  }),
  scenario(
    "native-artwork-catalog-correction",
    "An unchanged app renders signed artwork corrections, preserves local choices and refuses stale publication.",
    {
      prerequisites: ["desktop", "owned-fixture", "native-dialog"],
      host_resources: [...nativeResources, "native-dialog"],
      source: "desktop-artwork-correction-test.mts",
      qualification_only: true,
    },
  ),
  scenario(
    "native-default-cover-cache-conditions",
    "Every mapped cover survives an offline cached restart; missing bytes exercise backend refusal and fallback.",
    { source: "desktop-default-cover-test.mts", qualification_only: true },
  ),
  scenario(
    "native-reviewed-screenshot-display",
    "Compare native gallery thumbnails with the exact admitted screenshot bytes.",
    {
      source: "desktop-default-cover-test.mts",
      qualification_only: true,
      platforms: ["win32"],
    },
  ),
  scenario(
    "native-default-cover-display",
    "Accepted IGDB covers render in Catalog and details without client credentials.",
    {
      source: "desktop-default-cover-test.mts",
      qualification_only: true,
    },
  ),
]);

const smoke = [
  "empty-library",
  "native-error-recovery",
  "native-library-selection-review",
  "native-catalog-update-dialog",
  "keyboard-layout",
  "native-application-update-preferences",
  "appearance-restart",
  "accessibility",
  "native-controller-large-list",
  "native-expanded-navigation-copy",
  "native-workspace-refresh-recovery",
  "install-progress-cancellation",
  "install-commit-refresh-recovery",
];
const ownedLifecycle = [
  "native-external-cli-reconciliation",
  "native-preparation-review-and-play",
  "native-ready-detail-composition",
  "native-game-return-continuity",
  "native-game-update-review",
  "native-missing-readiness-recovery",
  "native-retained-contract-repair-state",
  "native-preparation-cancellation",
  "native-interrupted-preparation-recovery",
  "native-update-settings-save-without-execution",
  "native-release-channel-selection-and-restart",
  "native-reviewed-backup-restore-and-delete",
  "native-reviewed-steam-entry-add-and-remove",
  "native-reviewed-steam-batch-add",
  "native-source-intake-and-discovery-dialogs",
  "native-primary-file-pickers",
  "native-reviewed-installed-game-removal",
  "native-reviewed-source-reference-removal",
  "native-reviewed-existing-install-copy",
  "native-library-move-invalidates-prior-reviews",
  "native-contextual-cli-handoff",
];

export const DESKTOP_PROFILES = Object.freeze({
  smoke: Object.freeze(smoke),
  presentation: Object.freeze([
    "empty-library",
    "native-catalog-update-dialog",
    "keyboard-layout",
    "native-application-update-preferences",
    "native-localization-foundation",
    "accessibility",
    "native-controller-large-list",
    "native-expanded-navigation-copy",
  ]),
  restart: Object.freeze(["appearance-restart", "native-workspace-refresh-recovery"]),
  artwork: Object.freeze(["native-local-artwork-picker-and-recovery"]),
  "owned-lifecycle": Object.freeze(ownedLifecycle),
  full: Object.freeze([...smoke, ...ownedLifecycle, "native-local-artwork-picker-and-recovery"]),
});

export const desktopScenarioById = new Map(DESKTOP_SCENARIOS.map((item) => [item.id, item]));

function requireDesktopScenario(id: string): Readonly<DesktopScenario> {
  const item = desktopScenarioById.get(id);
  if (!item) throw new Error(`Unknown desktop scenario: ${id}`);
  return item;
}

function ordered(ids: Iterable<string>) {
  const selected = new Set(ids);
  return DESKTOP_SCENARIOS.filter((item) => selected.has(item.id)).map((item) => item.id);
}

function dependencyClosure(ids: readonly string[]) {
  const closure = new Set<string>();
  const visit = (id: string, chain: readonly string[] = []): void => {
    if (chain.includes(id))
      throw new Error(`Desktop scenario dependency cycle: ${[...chain, id].join(" -> ")}`);
    const item = desktopScenarioById.get(id);
    if (!item) throw new Error(`Unknown desktop scenario dependency: ${id}`);
    for (const dependency of item.dependencies) {
      closure.add(dependency);
      visit(dependency, [...chain, id]);
    }
  };
  for (const id of ids) visit(id);
  return closure;
}

export function resolveDesktopSelection({
  profile,
  scenarios = [],
  reloadCycles = 0,
  defaultProfile = "smoke",
  platform = process.platform,
}: {
  profile?: string | null | undefined;
  scenarios?: readonly string[];
  reloadCycles?: number;
  defaultProfile?: string;
  platform?: NodeJS.Platform;
} = {}) {
  if (profile && scenarios.length) throw new Error("--profile and --scenario cannot be combined");
  const selectedProfile = profile ?? (scenarios.length ? null : defaultProfile);
  const profileScenarios = selectedProfile
    ? Object.entries(DESKTOP_PROFILES).find(([name]) => name === selectedProfile)?.[1]
    : undefined;
  if (selectedProfile && !profileScenarios)
    throw new Error(`Unknown desktop profile: ${selectedProfile}`);
  const requested = profileScenarios ? [...profileScenarios] : [...scenarios];
  if (!requested.length) throw new Error("Desktop verification selected no scenarios");
  if (selectedProfile && reloadCycles > 0) requested.push("native-repeated-library-reload");
  if (!selectedProfile && reloadCycles > 0 && !requested.includes("native-repeated-library-reload"))
    throw new Error(
      "--reload-cycles with exact selection requires --scenario native-repeated-library-reload",
    );
  if (requested.includes("native-repeated-library-reload") && reloadCycles < 1)
    throw new Error("native-repeated-library-reload requires --reload-cycles 1..25");
  const unknown = requested.filter((id) => !desktopScenarioById.has(id));
  if (unknown.length)
    throw new Error(`Unknown desktop scenario: ${[...new Set(unknown)].join(", ")}`);
  const uniqueRequested = ordered(requested);
  // Supplied projections remain cached until this Windows chooser session closes.
  if (
    uniqueRequested.includes("native-secondary-panel-presentation") &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error("Native secondary-panel presentation requires one standalone Windows scenario");
  if (
    uniqueRequested.includes("native-collection-artwork-presentation") &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error(
      "native-collection-artwork-presentation requires one standalone Windows scenario",
    );
  if (
    uniqueRequested.includes("native-interface-size") &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error("native-interface-size requires one standalone Windows scenario");
  if (
    uniqueRequested.includes("native-linux-interrupted-preparation") &&
    (uniqueRequested.length !== 1 || platform !== "linux")
  )
    throw new Error("native-linux-interrupted-preparation requires one standalone Linux scenario");
  if (
    uniqueRequested.includes("native-update-acquisition-lifecycle") &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error("native-update-acquisition-lifecycle requires one standalone Windows scenario");
  if (
    uniqueRequested.includes("native-managed-copy-result") &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error("native-managed-copy-result requires one standalone Windows scenario");
  if (uniqueRequested.includes("native-preliminary-selected-setup")) {
    if (uniqueRequested.length !== 1)
      throw new Error("native-preliminary-selected-setup requires one exact standalone scenario");
    if (platform !== "win32") throw new Error("native-preliminary-selected-setup requires Windows");
  }
  if (uniqueRequested.includes("native-saved-folder-hash-resume")) {
    if (uniqueRequested.length !== 1)
      throw new Error("native-saved-folder-hash-resume requires one exact standalone scenario");
    if (platform !== "win32") throw new Error("native-saved-folder-hash-resume requires Windows");
  }
  if (uniqueRequested.includes("native-preliminary-source-review")) {
    if (uniqueRequested.length !== 1)
      throw new Error("native-preliminary-source-review requires one exact standalone scenario");
    if (platform !== "win32") throw new Error("native-preliminary-source-review requires Windows");
  }
  if (
    uniqueRequested.includes("native-large-discovery-setup-review") &&
    (uniqueRequested.length !== 1 || !["win32", "linux"].includes(platform))
  )
    throw new Error(
      "native-large-discovery-setup-review requires one standalone Windows/Linux scenario",
    );
  if (
    uniqueRequested.includes("native-reviewed-discovery-setup-batch") &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error(
      "native-reviewed-discovery-setup-batch requires one standalone Windows scenario",
    );
  if (
    uniqueRequested.includes("native-standing-setup-source-return") &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error("native-standing-setup-source-return requires one standalone Windows scenario");
  if (
    uniqueRequested.includes("native-game-settings-review") &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error("native-game-settings-review requires one standalone Windows scenario");
  if (uniqueRequested.includes("native-selected-setup-completion")) {
    if (uniqueRequested.length !== 1)
      throw new Error("native-selected-setup-completion requires one exact standalone scenario");
    if (!["win32", "linux"].includes(platform))
      throw new Error("native-selected-setup-completion requires Windows or Linux");
  }
  if (uniqueRequested.includes("native-startup-network-diagnostic") && uniqueRequested.length !== 1)
    throw new Error("native-startup-network-diagnostic requires one exact standalone scenario");
  if (
    uniqueRequested.includes("native-linux-packaged-webview-boundary") &&
    uniqueRequested.length !== 1
  )
    throw new Error(
      "native-linux-packaged-webview-boundary requires one exact standalone scenario",
    );
  if (
    uniqueRequested.includes("native-linux-webview-origin-boundary") &&
    uniqueRequested.length !== 1
  )
    throw new Error("native-linux-webview-origin-boundary requires one exact standalone scenario");
  if (uniqueRequested.includes("native-linux-webview-origin-boundary") && platform !== "linux")
    throw new Error("native-linux-webview-origin-boundary requires Linux");
  if (uniqueRequested.includes("native-library-organization-restart") && platform !== "win32")
    throw new Error("native-library-organization-restart requires Windows");
  if (uniqueRequested.includes("native-game-first-installed-mm")) {
    if (uniqueRequested.length !== 1)
      throw new Error("native-game-first-installed-mm requires one exact standalone scenario");
    if (platform !== "win32") throw new Error("native-game-first-installed-mm requires Windows");
  }
  if (uniqueRequested.includes("native-game-first-installed-picori")) {
    if (uniqueRequested.length !== 1)
      throw new Error("native-game-first-installed-picori requires one exact standalone scenario");
    if (platform !== "win32")
      throw new Error("native-game-first-installed-picori requires Windows");
  }
  if (uniqueRequested.includes("native-game-first-choice-and-restart")) {
    if (uniqueRequested.length !== 1)
      throw new Error(
        "native-game-first-choice-and-restart requires one exact standalone scenario",
      );
    if (platform !== "win32")
      throw new Error("native-game-first-choice-and-restart requires Windows");
  }
  if (uniqueRequested.includes("native-startup-network-diagnostic") && platform !== "win32")
    throw new Error("native-startup-network-diagnostic requires Windows");
  if (uniqueRequested.includes("native-saved-folder-selected-setup")) {
    if (uniqueRequested.length !== 1)
      throw new Error("native-saved-folder-selected-setup requires one exact standalone scenario");
    if (!["win32", "linux"].includes(platform))
      throw new Error("native-saved-folder-selected-setup requires Windows or Linux");
  }
  if (uniqueRequested.includes("native-external-runtime-review") && uniqueRequested.length !== 1)
    throw new Error("native-external-runtime-review requires one exact standalone scenario");
  if (
    uniqueRequested.includes("native-library-recovery-bundle") &&
    (uniqueRequested.length !== 1 || !["win32", "linux"].includes(platform))
  )
    throw new Error(
      "native-library-recovery-bundle requires one standalone Windows or Linux scenario",
    );
  const hostPublication = hostPublicationScenarios.find((id) => uniqueRequested.includes(id));
  if (hostPublication && (uniqueRequested.length !== 1 || platform !== "win32"))
    throw new Error(`${hostPublication} requires one standalone Windows scenario`);
  if (
    uniqueRequested.includes("native-real-prepared-runtime") &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error("native-real-prepared-runtime requires one exact standalone Windows scenario");
  if (
    uniqueRequested.includes("native-registered-source-reuse") &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error(
      "native-registered-source-reuse requires one exact standalone Windows scenario",
    );
  if (uniqueRequested.includes("native-external-runtime-review") && platform !== "win32")
    throw new Error("native-external-runtime-review requires Windows");
  if (
    uniqueRequested.includes("native-direct-preparation-recovery") &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error("native-direct-preparation-recovery requires one standalone Windows scenario");
  if (
    (uniqueRequested.includes("native-late-listener-disposal") ||
      uniqueRequested.includes("native-rejected-listener-registration")) &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error("Operation listener qualification requires one standalone Windows scenario");
  if (
    uniqueRequested.includes("native-startup-preferences-recovery") &&
    uniqueRequested.length !== 1
  )
    throw new Error("native-startup-preferences-recovery requires one exact standalone scenario");
  if (uniqueRequested.includes("native-startup-library-recovery") && uniqueRequested.length !== 1)
    throw new Error("native-startup-library-recovery requires one exact standalone scenario");
  if (uniqueRequested.includes("native-library-switch-recovery") && uniqueRequested.length !== 1)
    throw new Error("native-library-switch-recovery requires one exact standalone scenario");
  if (
    uniqueRequested.includes("native-closed-preparation-recovery") &&
    uniqueRequested.length !== 1
  )
    throw new Error("native-closed-preparation-recovery requires one exact standalone scenario");
  if (
    uniqueRequested.includes("native-reviewed-screenshot-display") &&
    (uniqueRequested.length !== 1 || platform !== "win32")
  )
    throw new Error("native-reviewed-screenshot-display requires one standalone Windows scenario");
  const nonRunnable = uniqueRequested.filter((id) => !requireDesktopScenario(id).runnable);
  if (!selectedProfile && nonRunnable.length)
    throw new Error(`${nonRunnable.join(", ")} is an acceptance gap, not a runnable scenario`);
  const selected = uniqueRequested.filter((id) => requireDesktopScenario(id).runnable);
  const dependencies = dependencyClosure(selected);
  const selectedSet = new Set(selected);
  const setup = ordered([...dependencies].filter((id) => !selectedSet.has(id)));
  const executed = new Set([...selected, ...setup]);
  if (
    executed.has("native-staged-update-composition") &&
    executed.has("native-preparation-review-and-play")
  )
    throw new Error(
      "Staged-update composition and preparation must use separate fresh libraries; the staged fixture is intentionally retained",
    );
  if (executed.has("native-library-layout") && executed.has("native-preparation-cancellation"))
    throw new Error(
      "Library layout and preparation cancellation must use separate fresh libraries; their JakII fixture modes differ",
    );
  const excluded = DESKTOP_SCENARIOS.filter(
    (item) => !executed.has(item.id) && !nonRunnable.includes(item.id),
  ).map((item) => item.id);
  const prerequisites = [
    ...new Set([...selected, ...setup].flatMap((id) => requireDesktopScenario(id).prerequisites)),
  ];
  const hostResources = [
    ...new Set([...selected, ...setup].flatMap((id) => requireDesktopScenario(id).host_resources)),
  ];
  return {
    profile: selectedProfile,
    requested_scenarios: uniqueRequested,
    selected_scenarios: selected,
    setup_scenarios: setup,
    excluded_scenarios: excluded,
    known_gaps: nonRunnable.map((id) => ({
      scenario: id,
      reason: requireDesktopScenario(id).reason,
    })),
    prerequisites,
    host_resources: hostResources,
  };
}

export function catalogReport() {
  return DESKTOP_SCENARIOS.map((item) => ({
    ...item,
    profiles: Object.entries(DESKTOP_PROFILES)
      .filter(([, ids]) => ids.includes(item.id))
      .map(([name]) => name),
  }));
}

export type DesktopSelection = ReturnType<typeof resolveDesktopSelection>;

export function desktopHarnessDeadlineMs(
  selection: Pick<DesktopSelection, "selected_scenarios" | "setup_scenarios">,
) {
  // Run44395050884/job135122626818 took749.558s with one staged case still
  // unrun. Give only this six-case aggregate finite headroom for that case,
  // debug IPC variance and owned cleanup; standalone/product waits stay intact.
  const installSteamArtwork = [
    "install-progress-cancellation",
    "install-commit-refresh-recovery",
    "native-staged-update-composition",
    "native-reviewed-steam-entry-add-and-remove",
    "native-reviewed-steam-batch-add",
    "native-local-artwork-picker-and-recovery",
  ];
  if (
    selection.setup_scenarios.length === 0 &&
    selection.selected_scenarios.length === installSteamArtwork.length &&
    installSteamArtwork.every((id) => selection.selected_scenarios.includes(id))
  )
    return 1_800_000;
  // Hosted job 141396608996 spent 261 s on keyboard layout and exhausted the
  // six-minute profile budget during Update Settings. Keep time for the
  // remaining presentation scenarios and the owned exit without changing
  // the per-scenario waits or the standalone keyboard budget.
  if (
    selection.setup_scenarios.length === 0 &&
    selection.selected_scenarios.length === DESKTOP_PROFILES.presentation.length &&
    DESKTOP_PROFILES.presentation.every((id) => selection.selected_scenarios.includes(id))
  )
    return 720_000;
  // Windows source ba53fbae reached all four imports and the Logo focus capture
  // at 567 s. Nine remaining role reviews each read back the edited role and
  // its peers. Give this standalone harness 20 minutes without changing any
  // individual picker, operation, readback, or cleanup wait.
  if (
    selection.setup_scenarios.length === 0 &&
    selection.selected_scenarios.length === 1 &&
    selection.selected_scenarios[0] === "native-local-artwork-picker-and-recovery"
  )
    return 1_200_000;
  // On Windows, 26a0748b reached the repaired workspace and began its final
  // restart before the 180 s watchdog stopped the driver. Allow time to check
  // the saved preferences after restart and join the owned processes.
  if (selection.selected_scenarios.includes("native-startup-preferences-recovery")) return 360_000;
  // Job 137029359741 completed both themes' cover and row focus transitions.
  // Give this standalone run time for its remaining compact checks and cleanup.
  if (
    selection.selected_scenarios.length === 1 &&
    selection.selected_scenarios[0] === "native-library-layout"
  )
    return 300_000;
  // Preparation, two-theme secondary reviews, native file dialogs and owned exit joins.
  if (selection.selected_scenarios.includes("native-secondary-panel-presentation")) return 600_000;
  // Six public collection previews, two themes, compact capture and owned native exit.
  if (selection.selected_scenarios.includes("native-collection-artwork-presentation"))
    return 600_000;
  // Prepared-folder registration and relink plus separate draft validation and
  // fresh launch review. Keep the extra time within this Windows-only fixture.
  if (selection.selected_scenarios.includes("native-external-runtime-review")) return 420_000;
  // Real saved-folder checks plus three bounded input pickers, two library
  // handoffs and positive custody. Product/cancellation deadlines are unchanged.
  if (selection.selected_scenarios.includes("native-saved-folder-selected-setup")) return 600_000;
  // Native Game settings review: owned Windows install, reviewed save, readback
  // and stale refusal. Harness only.
  if (selection.selected_scenarios.includes("native-game-settings-review")) return 600_000;
  // Linux job 137029418197 had confirmed the exact preparation result when
  // the 600 s watchdog cut off the remaining readback, restart and cleanup.
  if (selection.selected_scenarios.includes("native-selected-setup-completion")) return 900_000;
  // Saved-source scan, two bounded installs, one fresh-session read and cleanup.
  if (selection.selected_scenarios.includes("native-large-discovery-setup-review")) return 600_000;
  if (selection.selected_scenarios.includes("native-reviewed-discovery-setup-batch"))
    return 600_000;
  if (selection.selected_scenarios.includes("native-standing-setup-source-return")) return 600_000;
  // Two ordinary downloads/setups, real launches, file repair and positive exit joins.
  if (selection.selected_scenarios.includes("native-registered-source-reuse")) return 1_200_000;
  if (selection.selected_scenarios.includes("native-game-first-installed-mm"))
    return gameFirstMMHarnessDeadlineMs;
  // Picori generates thousands of retained assets. Allow two finite 30-minute
  // collection observations, two five-minute operator exit observations, and
  // five minutes for custody, setup and cleanup. No product deadline or retry changes.
  if (selection.selected_scenarios.includes("native-game-first-installed-picori"))
    return 11_700_000;
  // The retained 2026-11-01 A1 attempt exhausted 180s verifying immutable
  // inputs before App launch. Allow finite room for custody, captures and restart;
  // keep every inner wait, identity check and cleanup unchanged.
  if (selection.selected_scenarios.includes("native-game-first-choice-and-restart")) return 600_000;
  // Three immutable upgrades, two owned live launches, reviews and positive exit joins.
  // Calibrated from 720 s (#4879): on hosted Windows the debug build reached the
  // fourth of seven phases after ~6 min with 16.5 s status reads, and its inner
  // script and held-transfer waits are now 60 s; inner failure and cleanup must
  // finish first. Harness only; product deadlines are unchanged.
  if (selection.selected_scenarios.includes("native-update-acquisition-lifecycle"))
    return 1_200_000;
  if (selection.selected_scenarios.includes("native-managed-copy-result")) return 600_000;
  // Five checkpoints, positive host/driver joins and fresh starts; harness only.
  if (usesHostPublicationHarness(selection.selected_scenarios)) return 720_000;
  // Includes source verification of the owned256MiB intervention fixture,
  // manual-content restore and its preparation/adoption prerequisites.
  const executed = selection.selected_scenarios.length + selection.setup_scenarios.length;
  const ordinary = Math.max(
    // The integrated full suite has 35 journeys plus two-theme capture matrices.
    // Its previous ten-minute watchdog expired during still-progressing native
    // file handling. Keep individual waits and cleanup unchanged.
    executed > 24 ? 20 * 60_000 : executed > 8 ? 10 * 60_000 : 3 * 60_000,
    // Windows job 136906004836 reached its 600 s watchdog after restore,
    // deletion and the first degraded-history capture. Keep another 10 min for
    // the remaining scenarios, evidence capture and owned process cleanup.
    selection.selected_scenarios.includes("native-reviewed-backup-restore-and-delete") ||
      selection.setup_scenarios.includes("native-reviewed-backup-restore-and-delete")
      ? 1_200_000
      : 0,
    // Hosted Windows job 136791041646 stopped after 81 s with the first of two
    // roles still settling. Allow the two picker/confirmation sequences,
    // bounded readback, reload and owned cleanup to run under one watchdog.
    selection.selected_scenarios.includes("native-local-artwork-picker-and-recovery") ? 600_000 : 0,
    // Native gallery opens live typed screenshots, verifies cached bytes and restores focus.
    selection.selected_scenarios.includes("native-reviewed-screenshot-display") ? 600_000 : 0,
    // Linux keyboard fixture readiness has two finite 90s phases; retain room
    // for real keyboard controls and owned cleanup without changing predicates.
    selection.selected_scenarios.includes("keyboard-layout") ? 360_000 : 0,
    // Calibrated from 300 s (#4879): hosted owned-handoff (run 43616138586) passed
    // the copy and move journeys and was still in the CLI handoff when the 300 s
    // watchdog stopped it; debug-build capability reads take 12-15 s. Harness only.
    selection.selected_scenarios.includes("native-library-recovery-bundle") ||
      selection.selected_scenarios.includes("native-library-move-invalidates-prior-reviews") ||
      selection.setup_scenarios.includes("native-library-move-invalidates-prior-reviews")
      ? 600_000
      : 0,
    // Calibrated from 180 s (#4879): hosted owned-sources (run 43616138586) reached
    // its 180 s watchdog during the source journeys' native dialogs and reviews on
    // the debug build. Harness only; inner waits are unchanged.
    selection.selected_scenarios.includes("native-source-intake-and-discovery-dialogs")
      ? 600_000
      : 0,
    // The standalone game update review (#4879) seeds an adopted installation,
    // then runs its review, dispositions and three supplied outcome cases, each
    // bounded at 60 s on the debug build. Within owned-ready it ran under the
    // 20-minute group watchdog; alone it would get only the 180 s default.
    selection.selected_scenarios.includes("native-game-update-review") ? 600_000 : 0,
    // Calibrated from 180 s (#4879): on hosted Windows the cancellation journey took
    // 76 s and interrupted recovery was still in its native cleanup confirmations
    // (up to 60 s each) after 87 s when the watchdog stopped it. Harness only.
    selection.selected_scenarios.includes("native-interrupted-preparation-recovery") ? 420_000 : 0,
    // Calibrated from 180 s (#4879): hosted Windows Steam reviews and confirmed writes
    // stay pending past 15 s each (now bounded at 60 s), and the two journeys make
    // seven such operations plus native consents. Harness only.
    selection.selected_scenarios.includes("native-reviewed-steam-batch-add") ||
      selection.selected_scenarios.includes("native-reviewed-steam-entry-add-and-remove")
      ? 600_000
      : 0,
    // Calibrated from 600 s (#4879): with the debug build's IPC, launch and reload
    // waits calibrated, hosted owned-ready (job 132439346320) completed preparation,
    // Try launch and two later journeys before the 600 s watchdog stopped it.
    // Harness only; individual waits and product deadlines are unchanged.
    // Moving the update review to its own group (#4879) left owned-ready at eight
    // executed scenarios, and run 43781898959 stopped it at the 180 s default. Its
    // release-channel restart journey keeps the allowance from eight executed.
    // Native run 17 combined 17 executed ordinary workflows and reached backup
    // restore at 20 minutes before the watchdog stopped its live driver. Larger owned
    // combinations get 40 minutes; the established eight-case and standalone budgets stay.
    (executed > 8 ||
      (executed === 8 &&
        selection.selected_scenarios.includes("native-release-channel-selection-and-restart"))) &&
      (selection.selected_scenarios.includes("native-preparation-review-and-play") ||
        selection.setup_scenarios.includes("native-preparation-review-and-play"))
      ? executed > 8
        ? 2_400_000
        : 1_200_000
      : 0,
  );
  const cacheConditions = selection.selected_scenarios.includes(
    "native-default-cover-cache-conditions",
  );
  if (!cacheConditions && !selection.selected_scenarios.includes("native-default-cover-display"))
    return ordinary;
  const catalog: unknown = JSON.parse(
    readFileSync(new URL("../crates/portcove-core/catalog/catalog.json", import.meta.url), "utf8"),
  );
  if (!isRecord(catalog) || !Array.isArray(catalog.ports))
    throw new Error("Invalid catalog port inventory");
  const covers = catalog.ports.filter((port: unknown) => {
    if (!isRecord(port)) throw new Error("Invalid catalog port entry");
    return isRecord(port.presentation) && Boolean(port.presentation.artwork);
  }).length;
  // Two themes per cover: existing card location (10s), image (15s), settling
  // (5s), and bounded navigation/capture allowance (10s). The detail subset
  // adds its existing waits. Individual deadlines and routine profiles stay fixed.
  const displayRuns =
    Number(cacheConditions) +
    Number(selection.selected_scenarios.includes("native-default-cover-display"));
  return (
    ordinary +
    displayRuns * (covers * 2 * 40_000 + Math.min(covers, 12) * 2 * 30_000) +
    (cacheConditions ? (selection.selected_scenarios.length === 1 ? 240_000 : 180_000) : 0)
  );
}
