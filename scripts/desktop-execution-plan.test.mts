import {
  nativeHelperDependencies,
  nativeHelperRegistryPath,
  nativeHelperSharedSources,
  captureDesktopReceiptInputs,
  observeDesktopHarnessInputs,
} from "./native-helper-dependencies.mts";
import assert from "node:assert/strict";
import { isRecord } from "./runtime-values.mts";
import { runDesktopModuleFixture } from "./fixtures/desktop-module-fixture.mts";
import { readFile, mkdtemp, rm, mkdir, writeFile } from "node:fs/promises";
import { verifyConsumedInputs } from "./retained-evidence.mts";
import os from "node:os";
import test from "node:test";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { stripTypeScriptTypes } from "node:module";
import { runTypeScriptInNewContext as runInNewContext } from "./test-source.mts";
import { fileIdentity } from "./development-evidence.mts";
import {
  resolveDesktopHarnessSelection,
  parseDesktopHarnessOptions,
  planDesktopExecution,
  nativeTransportReceiptSources,
} from "./desktop-execution-plan.mts";
import { resolveDesktopSelection, desktopHarnessDeadlineMs } from "./desktop-scenarios.mts";
import {
  installStandingPassObserver,
  readStandingPassObservations,
  restoreStandingPassObserver,
} from "../apps/desktop/scripts/desktop-standing-pass-observer.mts";
import { buildDesktopVerifyPlan } from "./desktop-verify.mts";
import { runOwnedFixtureJourneys } from "../apps/desktop/scripts/desktop-owned-fixture-journeys.mts";
import { retainNativeCustody as retainOwnedNativeCustody } from "../apps/desktop/scripts/desktop-owned-native-session.mts";
import baseline from "./desktop-execution-baseline.mts";
import type { DesktopSelection } from "./desktop-scenarios.mts";
type KnownGap = DesktopSelection["known_gaps"][number];
import type { OwnedFixtureJourneys } from "../apps/desktop/scripts/desktop-owned-fixture-journeys.mts";
const executableNames = {
  app: "baseline-app.exe",
  driver: "baseline-driver.exe",
  "native-driver": "baseline-native-driver.exe",
  "preparation-cli": "baseline-cli.exe",
  "preparation-tool": "baseline-tool.exe",
};

void test("the game settings review plans one owned Windows fixture", () => {
  const id = "native-game-settings-review";
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.deepEqual(selection.selected_scenarios, [id]);
  assert.deepEqual(selection.setup_scenarios, []);
  assert.equal(plan.fixtures.gameSettingsJourney, true);
  assert.equal(plan.fixtures.install, true);
  assert.deepEqual(plan.build.cliFeatures, ["portcove-cli/qualification-fixtures"]);
  assert.ok(plan.build.qualificationFeatures.includes("qualification-fixtures"));
  assert.throws(
    () => resolveDesktopSelection({ scenarios: [id], platform: "linux" }),
    /standalone Windows/,
  );
  assert.throws(
    () => resolveDesktopSelection({ scenarios: [id, "empty-library"], platform: "win32" }),
    /standalone Windows/,
  );
});

void test("native review presentation dependency is retained once for every platform and profile", () => {
  const dependency = "apps/desktop/scripts/desktop-review-presentation.mts";
  assert.equal(nativeTransportReceiptSources.filter((source) => source === dependency).length, 1);
  for (const platform of ["win32", "linux", "darwin"] as const)
    for (const profile of ["smoke", "presentation", "full"])
      assert.equal(
        planDesktopExecution(resolveDesktopSelection({ platform, profile }), {
          platform,
        }).receiptInputs.filter((input) => input.kind === "file" && input.path === dependency)
          .length,
        1,
        `${platform}/${profile}`,
      );
});

void test("native display identity dependency retains the exact helper consumed by preparation", async () => {
  const preparation = new URL(
    "../apps/desktop/scripts/desktop-preparation-test.mts",
    import.meta.url,
  );
  const executed = stripTypeScriptTypes(await readFile(preparation, "utf8"), { mode: "strip" });
  const identityImport = executed.match(
    /import\s*\{\s*gameTitle,\s*gameIdentityLabel\s*\}\s*from\s*["']([^"']+)["']/u,
  );
  assert.ok(identityImport?.[1], "Preparation must use the shared display identity contract");
  const dependency = new URL(identityImport[1], preparation);
  const expected = "apps/desktop/src/port-identity.ts";
  assert.equal(
    fileURLToPath(dependency),
    fileURLToPath(new URL(`../${expected}`, import.meta.url)),
  );
  assert.equal(nativeTransportReceiptSources.filter((source) => source === expected).length, 1);
  // Preparation is statically imported even for smoke. Capture its actual pure
  // identity dependency once for every platform/profile, without widening build
  // features or treating captured source as proof that a journey executed.
  for (const platform of ["win32", "linux", "darwin"] as const)
    for (const profile of ["smoke", "presentation", "full"])
      assert.equal(
        planDesktopExecution(resolveDesktopSelection({ platform, profile }), {
          platform,
        }).receiptInputs.filter((input) => input.kind === "file" && input.path === expected).length,
        1,
      );
});

void test("Windows retained custody keeps its hold even when failure evidence cannot be published", async () => {
  for (const publicationFails of [false, true]) {
    const calls: string[] = [];
    const holding = new Error("injected retained hold");
    const publicationFailure = new Error("disk failure");
    await assert.rejects(
      () =>
        retainOwnedNativeCustody({
          publish: async () => {
            calls.push("publish");
            if (publicationFails) throw publicationFailure;
          },
          reportPublicationFailure: (error) => {
            assert.equal(error, publicationFailure);
            calls.push("report");
          },
          reportRetained: () => {
            calls.push("report");
          },
          hold: async () => {
            calls.push("hold");
            throw holding;
          },
        }),
      (error: unknown) => error === holding,
    );
    assert.deepEqual(
      calls,
      publicationFails ? ["publish", "report", "report", "hold"] : ["publish", "report", "hold"],
    );
  }
});

void test("native interface enlargement retains its exact assertion source without changing ordinary profiles", () => {
  const id = "native-interface-size";
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
  assert.deepEqual(selection.selected_scenarios, [id]);
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.equal(
    plan.receiptInputs.filter(
      (input) =>
        input.kind !== "executable" &&
        receiptFilePath(input) === "apps/desktop/scripts/desktop-interface-size-test.mts",
    ).length,
    1,
  );
  for (const profile of ["smoke", "presentation", "full"])
    assert.ok(
      !resolveDesktopSelection({ profile, platform: "win32" }).selected_scenarios.includes(id),
    );
  assert.throws(() => resolveDesktopSelection({ scenarios: [id], platform: "linux" }));
});

void test("actual collection artwork stays standalone with normal builds and native review custody", () => {
  const id = "native-collection-artwork-presentation";
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.deepEqual(selection.selected_scenarios, [id]);
  assert.deepEqual(selection.setup_scenarios, []);
  assert.deepEqual(selection.prerequisites, ["desktop"]);
  assert.equal(desktopHarnessDeadlineMs(selection), 600_000);
  assert.equal(plan.session.reviewedWorkflowSession, true);
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.fixtures.owned, false);
  assert.deepEqual(plan.build.qualificationFeatures, []);
  assert.deepEqual(plan.build.cliFeatures, []);
  for (const file of ["desktop-collection-artwork-test.mts", "desktop-review-controls.mts"])
    assert.equal(
      plan.receiptInputs.filter(
        (input) => input.kind === "file" && input.path === `apps/desktop/scripts/${file}`,
      ).length,
      1,
    );
  for (const profile of ["smoke", "presentation", "artwork", "full"])
    assert.ok(
      !resolveDesktopSelection({ profile, platform: "win32" }).selected_scenarios.includes(id),
    );
  assert.throws(
    () => resolveDesktopSelection({ scenarios: [id, "empty-library"], platform: "win32" }),
    /standalone/u,
  );
  for (const platform of ["linux", "darwin"] as const)
    assert.throws(() => resolveDesktopSelection({ scenarios: [id], platform }), /standalone/u);
});

void test("real prepared runtimes use production builds and positive owned closure", () => {
  const id = "native-real-prepared-runtime";
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.deepEqual(selection.selected_scenarios, [id]);
  assert.deepEqual(selection.setup_scenarios, []);
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.session.cleanupName, "real-prepared-runtime");
  assert.equal(plan.fixtures.owned, true);
  assert.deepEqual(plan.build.cliFeatures, []);
  assert.deepEqual(plan.build.qualificationFeatures, []);
  assert.ok(
    plan.receiptInputs.some(
      (input) => input.kind === "file" && input.path === "scripts/desktop-real-runtime-inputs.mts",
    ),
  );
  assert.ok(
    plan.receiptInputs.some(
      (input) =>
        input.kind === "file" &&
        input.path === "apps/desktop/scripts/desktop-real-runtime-test.mts",
    ),
  );
  assert.ok(
    plan.receiptInputs.some(
      (input) => input.kind === "executable" && input.name === "preparation-cli",
    ),
  );
  assert.throws(() => resolveDesktopSelection({ scenarios: [id], platform: "linux" }));
  assert.throws(
    () => resolveDesktopSelection({ scenarios: [id, "empty-library"], platform: "win32" }),
    /standalone/,
  );
});

for (const id of ["native-host-publication-recovery", "native-library-recovery-interruption"]) {
  void test(`${id} is standalone, instrumented and positively supervised`, () => {
    const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
    const plan = planDesktopExecution(selection, { platform: "win32" });
    assert.deepEqual(selection.setup_scenarios, []);
    assert.equal(plan.session.identityBoundSession, true);
    assert.equal(plan.session.cleanupName, "host-publication");
    assert.deepEqual(plan.build.cliFeatures, ["portcove-core/qualification-fixtures"]);
    assert.equal(plan.fixtures.install, true);
    assert.equal(plan.fixtures.owned, true);
    assert.equal(plan.fixtures.holdFirstDownload, false);
    assert.deepEqual(plan.build.qualificationFeatures, ["qualification-fixtures"]);
    assert.equal(desktopHarnessDeadlineMs(selection), 720_000);
    assert.ok(
      plan.receiptInputs.some(
        (input) =>
          input.kind === "file" &&
          input.path === "apps/desktop/scripts/desktop-host-publication-test.mts",
      ),
    );
    assert.throws(() => resolveDesktopSelection({ scenarios: [id], platform: "linux" }));
    assert.throws(
      () => resolveDesktopSelection({ scenarios: [id, "empty-library"], platform: "win32" }),
      /standalone/,
    );
  });
}

void test("selected completion captures and verifies its serialized focus observer source", async (t) => {
  const source = "apps/desktop/scripts/desktop-completion-focus.mts";
  for (const platform of ["win32", "linux"] as const) {
    const plan = planDesktopExecution(
      resolveDesktopSelection({ scenarios: ["native-selected-setup-completion"], platform }),
      { platform },
    );
    assert.equal(
      plan.receiptInputs.filter((input) => input.kind === "file" && input.path === source).length,
      1,
    );
  }
  // Retained custody must stay outside disposable TMP/TEMP roots from dev-storage.
  const parent = path.join(os.homedir(), ".portcove-test-fixtures");
  await mkdir(parent, { recursive: true, mode: 0o700 });
  const directory = await mkdtemp(path.join(parent, "portcove-focus-custody-"));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const file = path.join(directory, source);
  await mkdir(path.dirname(file), { recursive: true });
  const original = await readFile(new URL(`../${source}`, import.meta.url));
  await writeFile(file, original);
  const output = path.join(directory, "output");
  await mkdir(output);
  const inputs = await captureDesktopReceiptInputs({
    root: directory,
    values: { app: process.execPath },
    plan: {
      receiptInputs: [
        { kind: "executable", name: "app" },
        { kind: "file", path: source },
      ],
      selection: { selected_scenarios: ["native-selected-setup-completion"] },
    },
    output,
    revision: "a".repeat(40),
    retainedRoot: path.join(directory, "retained"),
    // Isolate source custody; the native-helper suite checks the full declaration graph.
    validate: async () => [],
  });
  const retained = inputs.map((input) => {
    assert.ok("retained" in input);
    return input;
  });
  await verifyConsumedInputs(retained);
  const changed = Buffer.from(original);
  changed[0] = changed[0] === 65 ? 66 : 65;
  await writeFile(file, changed);
  await assert.rejects(
    verifyConsumedInputs(retained),
    /Live execution input changed after capture/u,
  );
  await writeFile(file, original);
  await verifyConsumedInputs(retained);
});

void test("Linux origin qualification is explicit, standalone and feature scoped", () => {
  const id = "native-linux-webview-origin-boundary";
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "linux" });
  const plan = planDesktopExecution(selection, { platform: "linux" });
  assert.deepEqual(selection.selected_scenarios, [id]);
  assert.deepEqual(selection.setup_scenarios, []);
  assert.deepEqual(plan.build.qualificationFeatures, ["native-compatibility-qualification"]);
  assert.deepEqual(plan.build.cliFeatures, []);
  assert.throws(() => resolveDesktopSelection({ scenarios: [id], platform: "win32" }));
  assert.throws(
    () => resolveDesktopSelection({ scenarios: [id, "empty-library"], platform: "linux" }),
    /standalone/,
  );
  for (const profile of ["smoke", "full"]) {
    const ordinary = resolveDesktopSelection({ profile, platform: "linux" });
    assert.ok(!ordinary.selected_scenarios.includes(id));
    assert.ok(
      !planDesktopExecution(ordinary, { platform: "linux" }).build.qualificationFeatures.includes(
        "native-compatibility-qualification",
      ),
    );
  }
});

void test("hash continuation routes only the isolated selected-setup fixture with positive closure", () => {
  const selection = resolveDesktopSelection({
    scenarios: ["native-saved-folder-hash-resume"],
    platform: "win32",
  });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.deepEqual(selection.setup_scenarios, []);
  assert.equal(desktopHarnessDeadlineMs(selection), 180_000);
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.session.cleanupName, "saved-folder-hash-resume");
  assert.equal(plan.fixtures.hashResumeJourney, true);
  assert.equal(plan.fixtures.sourceJourney, true);
  assert.equal(plan.fixtures.completionJourney, false);
  assert.equal(plan.fixtures.holdFirstDownload, false);
  assert.deepEqual(familyMembers(plan, "selected-setup"), [
    { id: "native-saved-folder-hash-resume", role: "selected" },
  ]);
  assert.deepEqual(familyMembers(plan, "preparation"), []);
  assert.ok(
    plan.receiptInputs.some(
      (item) => item.path === "apps/desktop/scripts/desktop-source-dialog-test.mts",
    ),
  );
  for (const platform of ["linux", "darwin"] as const)
    assert.throws(
      () => resolveDesktopSelection({ scenarios: ["native-saved-folder-hash-resume"], platform }),
      /requires Windows/,
    );
  assert.throws(
    () =>
      resolveDesktopSelection({
        scenarios: ["native-saved-folder-hash-resume", "native-selected-setup-completion"],
        platform: "win32",
      }),
    /standalone/,
  );
});

void test("execution planning preserves the independently reviewed pre-change oracle", () => {
  assert.equal(baseline.starting_main, "a9e3db4e6cd9fd41111b58705e4fa54790eb57d7");
  assert.equal(baseline.rows.length, 222);
  for (const row of baseline.rows) {
    if (row.selection_error) {
      // Keep the historical rejection bytes intact. #244 now admits only these
      // two exact Linux opt-ins, with the existing fixture and deadline contract.
      const linuxOptIn =
        row.platform === "linux" &&
        row.options.scenarios?.length === 1 &&
        ["native-selected-setup-completion", "native-saved-folder-selected-setup"].includes(
          row.options.scenarios[0] ?? "",
        );
      if (linuxOptIn) {
        const selection = resolveDesktopSelection({
          ...row.options,
          platform: baselinePlatform(row.platform),
        });
        assert.deepEqual(selection.selected_scenarios, row.options.scenarios);
        assert.deepEqual(selection.setup_scenarios, []);
        assert.equal(
          desktopHarnessDeadlineMs(selection),
          row.options.scenarios?.[0] === "native-selected-setup-completion" ? 900_000 : 600_000,
        );
        const plan = planDesktopExecution(selection, { platform: baselinePlatform(row.platform) });
        assert.ok(plan.build.cliFeatures.includes("portcove-core/qualification-fixtures"));
        continue;
      }
      assert.throws(
        () => resolveDesktopSelection({ ...row.options, platform: baselinePlatform(row.platform) }),
        {
          message:
            row.options.scenarios?.length === 1 &&
            ["native-selected-setup-completion", "native-saved-folder-selected-setup"].includes(
              row.options.scenarios[0] ?? "",
            )
              ? `${row.options.scenarios[0]} requires Windows or Linux`
              : row.selection_error,
        },
      );
      continue;
    }
    assert(
      row.selection &&
        row.harness_admission &&
        row.serialized_verify_plan &&
        row.initial_receipt_inputs,
    );
    const selection = resolveDesktopSelection({
      ...row.options,
      platform: baselinePlatform(row.platform),
    });
    // Preserve the frozen oracle. New opt-in scenarios were absent from its
    // inventory and remain excluded from every historical execution.
    const historicalSelection = <Value extends { excluded_scenarios: readonly string[] }>(
      value: Value,
    ) => ({
      ...value,
      excluded_scenarios: value.excluded_scenarios.filter(
        (id) =>
          ![
            "native-controller-api-fallback",
            "native-reviewed-discovery-setup-batch",
            "native-standing-setup-source-return",
            "native-large-discovery-setup-review",
            "native-linux-webview-origin-boundary",
            "native-preliminary-source-review",
            "native-saved-folder-hash-resume",
            "native-preliminary-selected-setup",
            "native-linux-packaged-webview-boundary",
            "native-direct-preparation-recovery",
            "native-late-listener-disposal",
            "native-host-publication-recovery",
            "native-library-recovery-bundle",
            "native-library-recovery-interruption",
            "native-real-prepared-runtime",
            "native-registered-source-reuse",
            "native-linux-interrupted-preparation",
            "native-rejected-listener-registration",
            "native-interface-size",
            "native-library-layout",
            "native-secondary-panel-presentation",
            "native-collection-artwork-presentation",
            "native-reviewed-screenshot-display",
            "native-update-acquisition-lifecycle",
            "native-game-settings-review",
            "native-managed-copy-result",
            "native-library-organization-restart",
            "native-game-first-choice-and-restart",
            "native-game-first-installed-picori",
            "native-game-first-installed-mm",
          ].includes(id),
      ),
    });
    assert.ok(selection.excluded_scenarios.includes("native-game-settings-review"));
    assert.ok(!selection.selected_scenarios.includes("native-preliminary-source-review"));
    assert.ok(selection.excluded_scenarios.includes("native-preliminary-source-review"));
    assert.ok(!selection.selected_scenarios.includes("native-saved-folder-hash-resume"));
    assert.ok(selection.excluded_scenarios.includes("native-saved-folder-hash-resume"));
    assert.ok(!selection.selected_scenarios.includes("native-update-acquisition-lifecycle"));
    assert.ok(selection.excluded_scenarios.includes("native-update-acquisition-lifecycle"));
    assert.ok(!selection.selected_scenarios.includes("native-managed-copy-result"));
    assert.ok(selection.excluded_scenarios.includes("native-managed-copy-result"));
    assert.ok(!selection.selected_scenarios.includes("native-registered-source-reuse"));
    assert.ok(selection.excluded_scenarios.includes("native-registered-source-reuse"));
    assert.ok(!selection.selected_scenarios.includes("native-game-first-choice-and-restart"));
    assert.ok(selection.excluded_scenarios.includes("native-game-first-choice-and-restart"));
    assert.ok(!selection.selected_scenarios.includes("native-secondary-panel-presentation"));
    assert.ok(selection.excluded_scenarios.includes("native-secondary-panel-presentation"));
    assert.ok(!selection.selected_scenarios.includes("native-collection-artwork-presentation"));
    assert.ok(selection.excluded_scenarios.includes("native-collection-artwork-presentation"));
    for (const id of ["native-library-recovery-bundle", "native-library-recovery-interruption"]) {
      assert.ok(!selection.selected_scenarios.includes(id));
      assert.ok(!selection.setup_scenarios.includes(id));
      if (row.platform === "win32") assert.ok(selection.excluded_scenarios.includes(id));
    }
    // Keep the frozen oracle bytes. Local artwork now explicitly receives the
    // private fixture its running-app catalog lookup has always required.
    const artworkFixtureAdded =
      selection.selected_scenarios.includes("native-local-artwork-picker-and-recovery") &&
      !row.selection.prerequisites.includes("install-fixture");
    // The game update review now serves its offered release from the same
    // owned install fixture instead of the live provider API (#4879).
    const updateReviewSelected = [
      ...selection.selected_scenarios,
      ...selection.setup_scenarios,
    ].includes("native-game-update-review");
    const updateReviewFixtureAdded =
      updateReviewSelected && !row.selection.prerequisites.includes("install-fixture");
    const installFixtureAdded = artworkFixtureAdded || updateReviewFixtureAdded;
    // Prerequisites keep first-declaration order, and the update review declares
    // install-fixture straight after owned-fixture.
    const withInstallFixture = (prerequisites: string[]) => {
      if (!installFixtureAdded) return prerequisites;
      const owned = prerequisites.indexOf("owned-fixture");
      if (!updateReviewFixtureAdded || owned < 0) return [...prerequisites, "install-fixture"];
      return [
        ...prerequisites.slice(0, owned + 1),
        "install-fixture",
        ...prerequisites.slice(owned + 1),
      ];
    };
    const expectedSelection = structuredClone(row.selection);
    expectedSelection.prerequisites = withInstallFixture(expectedSelection.prerequisites);
    assert.deepEqual(historicalSelection(selection), expectedSelection);
    const plan = planDesktopExecution(selection, { platform: baselinePlatform(row.platform) });
    assert.deepEqual(historicalSelection(plan.selection), expectedSelection);
    // Frozen oracle retains every historical input. Registry additions and
    // deduplication affect receipt identities only, never dispatch/acceptance.
    const actualInputs = plan.receiptInputs.map((input) =>
      input.kind === "executable" ? executableName(input.name) : receiptFilePath(input),
    );
    for (const historical of row.initial_receipt_inputs)
      assert(actualInputs.includes(historical.replace(/\.mjs$/u, ".mts")), historical);
    for (const added of actualInputs.filter(
      (file) =>
        !row.initial_receipt_inputs.some(
          (historical) => historical.replace(/\.mjs$/u, ".mts") === file,
        ),
    ))
      assert(
        Object.hasOwn(nativeHelperDependencies, added) ||
          nativeHelperSharedSources.includes(added) ||
          nativeTransportReceiptSources.some((source) => source === added) ||
          (added === "scripts/fixtures/game-first-catalog-relationships.json" &&
            selection.selected_scenarios.includes("native-normal-package-webview-boundary")) ||
          ([
            "crates/portcove-core/catalog/catalog.json",
            "crates/portcove-core/catalog/listings.json",
          ].includes(added) &&
            (selection.selected_scenarios.includes("native-normal-package-webview-boundary") ||
              selection.selected_scenarios.includes("native-game-first-choice-and-restart"))) ||
          added === "apps/desktop/scripts/browser-script.mts" ||
          added === "apps/desktop/scripts/browser-readiness.mts" ||
          added === "apps/desktop/scripts/native-enlargement.mts" ||
          (added === "apps/desktop/scripts/desktop-completion-focus.mts" &&
            selection.selected_scenarios.includes("native-selected-setup-completion")) ||
          added === "scripts/native-readiness.mts" ||
          added === "scripts/acceptance-packet.mts" ||
          added === "apps/desktop/scripts/desktop-listener-lifetime-test.mts" ||
          (selection.prerequisites.includes("owned-fixture") &&
            [
              "apps/desktop/scripts/desktop-secondary-panels-test.mts",
              "apps/desktop/scripts/desktop-secondary-panels-probe.mts",
              "apps/desktop/scripts/desktop-secondary-panels-fixture.mts",
            ].includes(added)) ||
          (added === "apps/desktop/scripts/desktop-listener-lifetime-probe.mts" &&
            actualInputs.includes("apps/desktop/scripts/desktop-listener-lifetime-test.mts")) ||
          (installFixtureAdded &&
            [
              "apps/desktop/scripts/desktop-install-fixture.mts",
              "apps/desktop/scripts/desktop-install-test.mts",
            ].includes(added)) ||
          added === nativeHelperRegistryPath ||
          (added === "apps/desktop/scripts/desktop-qualification-history-test.mts" &&
            row.platform === "linux" &&
            selection.selected_scenarios.includes("native-default-cover-cache-conditions")),
        added,
      );
    assert.equal(new Set(actualInputs).size, actualInputs.length);

    if (!row.harness_admission.error) {
      const expectedSession = structuredClone(row.harness_admission);
      const reviewedWorkflowSession =
        row.platform === "win32" &&
        selection.selected_scenarios.some((id) =>
          [
            "install-progress-cancellation",
            "native-reviewed-existing-install-copy",
            "native-library-move-invalidates-prior-reviews",
            "native-contextual-cli-handoff",
            "native-library-layout",
            "native-staged-update-composition",
            "native-local-artwork-picker-and-recovery",
            "native-artwork-catalog-correction",
            "appearance-restart",
            "native-workspace-refresh-recovery",
          ].includes(id),
        );
      Object.assign(expectedSession, { reviewedWorkflowSession });
      // Retain the historical oracle while making interrupted recovery use the
      // existing Windows identity capture and positive-exit custody owner.
      if (
        row.platform === "win32" &&
        selection.selected_scenarios.includes("native-interrupted-preparation-recovery")
      ) {
        expectedSession.identityBoundSession = true;
        if (expectedSession.cleanupName === "backup-focus")
          expectedSession.cleanupName = "preparation-recovery";
      }
      // Keep the historical oracle; fixed Windows presentation/size acceptance
      // now selects the existing identity-bound capture and positive-exit owner.
      if (
        row.platform === "win32" &&
        (selection.profile === "presentation" ||
          (selection.selected_scenarios.length === 1 &&
            selection.selected_scenarios[0] === "native-interface-size"))
      ) {
        expectedSession.identityBoundSession = true;
        if (expectedSession.cleanupName === "backup-focus")
          expectedSession.cleanupName = "presentation";
      }
      // Preserve the historical oracle while requiring positive cleanup for
      // #1168's owned retained-data backup creation journey on Windows.
      if (
        row.platform === "win32" &&
        selection.selected_scenarios.includes("native-reviewed-backup-restore-and-delete")
      ) {
        expectedSession.identityBoundSession = true;
        expectedSession.cleanupName = "backup-review";
      }
      // Native input-boundary checks intentionally extend this Windows journey;
      // keep its historical oracle and require the existing positive-exit owner.
      if (
        row.platform === "win32" &&
        selection.selected_scenarios.includes("native-saved-folder-selected-setup")
      ) {
        expectedSession.identityBoundSession = true;
        expectedSession.cleanupName = "saved-folder-selected-setup";
      }
      // The retained oracle stays immutable; #244 deliberately adds positive
      // owned exit proof to the completion journey through the existing owner.
      if (selection.selected_scenarios.includes("native-selected-setup-completion")) {
        expectedSession.identityBoundSession = true;
        if (expectedSession.cleanupName === "backup-focus")
          expectedSession.cleanupName = "selected-setup-completion";
      }
      // #1168's retained rollback witness also requires the existing positive
      // exit owner. This intentional delta does not rewrite historical bytes.
      if (
        row.platform === "win32" &&
        selection.selected_scenarios.includes("native-retained-contract-repair-state")
      ) {
        expectedSession.identityBoundSession = true;
        if (expectedSession.cleanupName === "backup-focus")
          expectedSession.cleanupName = "retained-contract-repair";
      }
      // Current-update review uses the same positive Windows exit owner.
      // Keep the historical oracle unchanged and state the intentional delta.
      if (
        row.platform === "win32" &&
        selection.selected_scenarios.includes("native-game-update-review")
      ) {
        expectedSession.identityBoundSession = true;
        if (expectedSession.cleanupName === "backup-focus")
          expectedSession.cleanupName = "game-update-review";
      }
      // Source-reference removal adds positive Windows custody through the existing
      // owner. Preserve the oracle and restore explicit backup-focus name priority.
      if (
        row.platform === "win32" &&
        selection.selected_scenarios.includes("native-reviewed-source-reference-removal")
      ) {
        expectedSession.identityBoundSession = true;
        if (
          expectedSession.cleanupName === "backup-focus" &&
          !selection.selected_scenarios.includes("native-backup-delete-focus")
        )
          expectedSession.cleanupName = "source-reference-removal";
      }
      // Steam batch adds Windows custody without rewriting historical oracle bytes
      // or displacing any existing cleanup name, including explicit backup focus.
      if (
        row.platform === "win32" &&
        selection.selected_scenarios.includes("native-reviewed-steam-batch-add")
      ) {
        expectedSession.identityBoundSession = true;
        if (
          expectedSession.cleanupName === "backup-focus" &&
          !selection.selected_scenarios.includes("native-backup-delete-focus")
        )
          expectedSession.cleanupName = "steam-batch";
      }
      // #1155 cache restarts reuse the existing Linux birth-identity/exit owner.
      // Keep the historical oracle; only this intentional custody delta changes.
      if (
        row.platform === "linux" &&
        selection.selected_scenarios.includes("native-default-cover-cache-conditions")
      )
        expectedSession.historySession = true;
      if (reviewedWorkflowSession) {
        expectedSession.identityBoundSession = true;
        if (expectedSession.cleanupName === "backup-focus")
          expectedSession.cleanupName = "native-review";
      }
      assert.deepEqual(plan.session, expectedSession);
    }
    const expectedCliFeatures =
      updateReviewSelected && row.serialized_verify_plan.cli_features.length === 0
        ? ["portcove-core/qualification-fixtures"]
        : row.serialized_verify_plan.cli_features;
    assert.deepEqual(plan.build.cliFeatures, expectedCliFeatures);
    assert.deepEqual(
      plan.build.qualificationFeatures,
      installFixtureAdded
        ? ["qualification-fixtures"]
        : row.serialized_verify_plan.qualification_features,
    );
    assert.deepEqual(
      plan.fixtureFamilies.filter((entry) => entry.family).map((entry) => entry.family),
      baseline.dispatch.families.filter(
        (f) => f !== "preparation" || selection.prerequisites.includes("owned-fixture"),
      ),
    );
    assert(Object.isFrozen(plan));
    assert(Object.isFrozen(plan.selection.selected_scenarios));
    if (row.platform === process.platform) {
      const actual = buildDesktopVerifyPlan({
        selection,
        paths: { output_root: "<output>", target_directory: "<target>" },
        drivers: null,
        source: { revision: "<source>" },
        packages: [],
        frontendCommand: undefined,
      });
      const expected = {
        ...structuredClone(row.serialized_verify_plan),
        harness_deadline_ms: desktopHarnessDeadlineMs(selection),
      }; // Deliberately retained pre-change deadline owner.
      if (installFixtureAdded) {
        expected.prerequisites = withInstallFixture(expected.prerequisites);
        expected.qualification_features = ["qualification-fixtures"];
      }
      expected.cli_features = expectedCliFeatures;
      // This prerequisite now runs before lease/build; preserve the old oracle.
      Reflect.deleteProperty(actual, "frontend_command");
      // Admission metadata is independently checked by the current runner tests.
      Reflect.deleteProperty(actual, "required_output_resources");
      expected.phases = [
        "workspace-package-preflight",
        "desktop-doctor",
        "frontend-command-preflight",
        ...(expected.phases.includes("scenario-context-preflight")
          ? ["scenario-context-preflight"]
          : []),
        ...(expected.qualification_features.some(
          (feature: string) => feature === "qualification-fixtures",
        )
          ? ["checkpoint-feature-inventory", "checkpoint-feature-tests"]
          : []),
        ...expected.phases.filter(
          (phase) =>
            ![
              "workspace-package-preflight",
              "desktop-doctor",
              "scenario-context-preflight",
            ].includes(phase),
        ),
      ];
      assert.deepEqual(historicalSelection(actual), expected);
    }
  }
});

void test("library browsing receipts bind every confirmation helper exactly once", () => {
  const plan = planDesktopExecution(
    resolveDesktopSelection({
      scenarios: ["native-library-browsing-context"],
      platform: "win32",
    }),
  );
  for (const name of [
    "desktop-native-confirmation.mts",
    "native-confirmation.ps1",
    "native-window-discovery.ps1",
  ])
    assert.equal(
      plan.receiptInputs.filter((input) => input.path === `apps/desktop/scripts/${name}`).length,
      1,
    );
  for (const row of baseline.rows.filter((row) => !row.selection_error)) {
    const inputs = planDesktopExecution(
      resolveDesktopSelection({ ...row.options, platform: baselinePlatform(row.platform) }),
    ).receiptInputs;
    if (inputs.some((input) => input.path === "apps/desktop/scripts/native-confirmation.ps1"))
      assert.equal(
        inputs.filter((input) => input.path === "apps/desktop/scripts/native-window-discovery.ps1")
          .length,
        1,
      );
  }
});

void test("setup-only requirements and membership belong to the execution plan", () => {
  const selection = resolveDesktopSelection({
    scenarios: ["native-reviewed-installed-game-removal"],
    platform: "win32",
  });
  assert(selection.setup_scenarios.length > 0);
  const plan = planDesktopExecution(selection);
  assert.equal(plan.fixtures.owned, true);
  const preparation = familyMembers(plan, "preparation");
  for (const id of selection.setup_scenarios)
    assert(preparation.some((m) => m.id === id && m.role === "setup"));
  const copy = structuredClone(selection);
  planDesktopExecution(selection);
  assert.deepEqual(selection, copy);
});

void test("selected setup completion requires identity-bound positive exit evidence", () => {
  const completion = planDesktopExecution(
    resolveDesktopSelection({ scenarios: ["native-selected-setup-completion"], platform: "win32" }),
  );
  assert.equal(completion.session.identityBoundSession, true);
  assert.equal(completion.session.cleanupName, "selected-setup-completion");
  assert.equal(desktopHarnessDeadlineMs(completion.selection), 900_000);
  const discovery = planDesktopExecution(
    resolveDesktopSelection({
      scenarios: ["native-saved-folder-selected-setup"],
      platform: "win32",
    }),
    { platform: "win32" },
  );
  assert.equal(discovery.session.identityBoundSession, true);
  assert.equal(discovery.session.cleanupName, "saved-folder-selected-setup");
  assert.equal(desktopHarnessDeadlineMs(discovery.selection), 600_000);
  assert.ok(
    discovery.receiptInputs.some(
      (input) =>
        input.kind === "file" &&
        input.path === "apps/desktop/scripts/desktop-source-intake-boundaries-test.mts",
    ),
  );
});

void test("preliminary review is isolated and retains positive cleanup without setup execution", () => {
  const id = "native-preliminary-source-review";
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.deepEqual(selection.selected_scenarios, [id]);
  assert.deepEqual(selection.setup_scenarios, []);
  assert.equal(plan.fixtures.preliminaryJourney, true);
  assert.equal(plan.fixtures.completionJourney, false);
  assert.deepEqual(plan.build.cliFeatures, ["portcove-core/qualification-fixtures"]);
  assert.deepEqual(plan.build.qualificationFeatures, ["qualification-fixtures"]);
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.session.cleanupName, "preliminary-source-review");
  assert.equal(desktopHarnessDeadlineMs(selection), 180000);
  assert.equal(
    plan.receiptInputs.filter((input) => input.path?.endsWith("desktop-source-dialog-test.mts"))
      .length,
    1,
  );
  assert.throws(
    () => resolveDesktopSelection({ scenarios: [id, "empty-library"], platform: "win32" }),
    /standalone/,
  );
  assert.throws(() => resolveDesktopSelection({ scenarios: [id], platform: "linux" }), /Windows/);
});

void test("owned-ready keeps its 20-minute allowance without the update review", () => {
  // The hosted owned-ready group (#4879) runs seven scenarios plus the preparation
  // journey; branch run 43781898959 stopped it at the 180 s default.
  const selection = resolveDesktopSelection({
    scenarios: [
      "native-external-cli-reconciliation",
      "native-ready-detail-composition",
      "native-game-return-continuity",
      "native-missing-readiness-recovery",
      "native-retained-contract-repair-state",
      "native-update-settings-save-without-execution",
      "native-release-channel-selection-and-restart",
    ],
    platform: "win32",
  });
  assert.equal(selection.selected_scenarios.length + selection.setup_scenarios.length, 8);
  assert.equal(desktopHarnessDeadlineMs(selection), 1_200_000);
  // Alone, the release-channel journey keeps the ordinary allowance.
  assert.equal(
    desktopHarnessDeadlineMs(
      resolveDesktopSelection({
        scenarios: ["native-release-channel-selection-and-restart"],
        platform: "win32",
      }),
    ),
    180_000,
  );
});

void test("combined ordinary owned workflows allow settlement and cleanup after the retained 20-minute timeout", () => {
  const selection = resolveDesktopSelection({
    scenarios: [
      "native-library-browsing-context",
      "native-ready-detail-composition",
      "native-game-return-continuity",
      "native-missing-readiness-recovery",
      "native-retained-contract-repair-state",
      "native-preparation-cancellation",
      "native-interrupted-preparation-recovery",
      "native-update-settings-save-without-execution",
      "native-release-channel-selection-and-restart",
      "native-reviewed-backup-restore-and-delete",
      "native-source-intake-and-discovery-dialogs",
      "native-reviewed-installed-game-removal",
      "native-reviewed-source-reference-removal",
      "native-reviewed-existing-install-copy",
      "native-library-move-invalidates-prior-reviews",
      "native-contextual-cli-handoff",
    ],
    platform: "win32",
  });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.equal(selection.selected_scenarios.length + selection.setup_scenarios.length, 17);
  assert.deepEqual(selection.setup_scenarios, ["native-preparation-review-and-play"]);
  assert.deepEqual(plan.build.qualificationFeatures, []);
  assert.deepEqual(plan.build.cliFeatures, []);
  assert.equal(desktopHarnessDeadlineMs(selection), 2_400_000);
  for (const id of ["native-preparation-cancellation", "native-game-return-continuity"]) {
    const isolated = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
    assert.equal(desktopHarnessDeadlineMs(isolated), 180_000);
  }
});

void test("game-update review binds Windows cleanup and its own finite deadline", () => {
  for (const platform of ["win32", "linux"] as const) {
    const selection = resolveDesktopSelection({
      scenarios: ["native-game-update-review"],
      platform,
    });
    const plan = planDesktopExecution(selection, { platform });
    assert.equal(plan.session.identityBoundSession, platform === "win32");
    assert.equal(
      plan.session.cleanupName,
      platform === "win32" ? "game-update-review" : "backup-focus",
    );
    assert.deepEqual(selection.setup_scenarios, []);
    // Its own hosted group (#4879): review, dispositions and three 60 s-bounded
    // supplied outcomes after seeding an adopted installation.
    assert.equal(desktopHarnessDeadlineMs(selection), 600_000);
  }
});

void test("direct preparation recovery qualification is opt-in with positive identity cleanup", () => {
  const plan = planDesktopExecution(
    resolveDesktopSelection({
      scenarios: ["native-direct-preparation-recovery"],
      platform: "win32",
    }),
  );
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.session.cleanupName, "direct-preparation-recovery");
  assert.ok(
    plan.fixtureFamilies.some(
      (entry) =>
        entry.family === "preparation" &&
        entry.members?.some((member) => member.id === "native-direct-preparation-recovery"),
    ),
  );
  assert.deepEqual(plan.selection.setup_scenarios, []);
  assert.throws(
    () =>
      resolveDesktopSelection({
        scenarios: ["native-direct-preparation-recovery", "empty-library"],
        platform: "win32",
      }),
    /standalone/,
  );
});

for (const id of ["native-late-listener-disposal", "native-rejected-listener-registration"])
  void test(`${id} binds its imported probe and positive final cleanup`, () => {
    const plan = planDesktopExecution(
      resolveDesktopSelection({ scenarios: [id], platform: "win32" }),
    );
    assert.equal(plan.session.identityBoundSession, true);
    assert.equal(
      plan.session.cleanupName,
      id === "native-late-listener-disposal"
        ? "late-listener-disposal"
        : "rejected-listener-registration",
    );
    assert.ok(
      plan.fixtureFamilies.some(
        (entry) =>
          entry.family === "preparation" && entry.members?.some((member) => member.id === id),
      ),
    );
    assert.ok(
      plan.receiptInputs.some(
        (input) => input.path === "apps/desktop/scripts/desktop-listener-lifetime-test.mts",
      ),
    );
    assert.ok(plan.selection.prerequisites.includes("native-dialog"));
    assert.ok(plan.selection.host_resources.includes("native-dialog"));
    if (id === "native-rejected-listener-registration")
      for (const source of [
        "pnpm-workspace.yaml",
        "patches/tauri-apps-api-listen-callback-cleanup.patch",
      ])
        assert.ok(
          plan.receiptInputs.some((input) => input.kind === "file" && input.path === source),
        );
  });

void test("backup review requires identity-bound Windows cleanup within its lifecycle deadline", () => {
  for (const platform of ["win32", "linux"] as const) {
    const selection = resolveDesktopSelection({
      scenarios: ["native-reviewed-backup-restore-and-delete"],
      platform,
    });
    const plan = planDesktopExecution(selection, { platform });
    assert.equal(plan.session.identityBoundSession, platform === "win32");
    assert.equal(plan.session.cleanupName, platform === "win32" ? "backup-review" : "backup-focus");
    assert.equal(desktopHarnessDeadlineMs(selection), 1_200_000);
  }
});

void test("source-reference removal adds Windows custody without changing builds or setup", () => {
  const id = "native-reviewed-source-reference-removal";
  for (const platform of ["win32", "linux"] as const) {
    const selection = resolveDesktopSelection({ scenarios: [id], platform });
    const plan = planDesktopExecution(selection, { platform });
    assert.deepEqual(selection.selected_scenarios, [id]);
    assert.deepEqual(selection.setup_scenarios, ["native-preparation-review-and-play"]);
    assert.equal(plan.session.identityBoundSession, platform === "win32");
    assert.equal(
      plan.session.cleanupName,
      platform === "win32" ? "source-reference-removal" : "backup-focus",
    );
    assert.deepEqual(plan.build.cliFeatures, []);
    assert.deepEqual(plan.build.qualificationFeatures, []);
    assert.equal(plan.fixtures.owned, true);
    assert.ok(selection.prerequisites.includes("native-dialog"));
    assert.ok(selection.host_resources.includes("native-dialog"));
    assert.equal(desktopHarnessDeadlineMs(selection), 180000);
  }
  for (const [other, cleanupName] of [
    ["native-reviewed-backup-restore-and-delete", "backup-review"],
    ["native-game-update-review", "game-update-review"],
    ["native-retained-contract-repair-state", "retained-contract-repair"],
    ["native-backup-delete-focus", "backup-focus"],
  ] as const) {
    for (const scenarios of [
      [id, other],
      [other, id],
    ]) {
      const plan = planDesktopExecution(resolveDesktopSelection({ scenarios, platform: "win32" }), {
        platform: "win32",
      });
      assert.equal(plan.session.identityBoundSession, true);
      assert.equal(plan.session.cleanupName, cleanupName);
    }
  }
});

void test("Steam batch adds Windows custody without changing builds, setup or cleanup priorities", () => {
  const id = "native-reviewed-steam-batch-add";
  for (const platform of ["win32", "linux"] as const) {
    const selection = resolveDesktopSelection({ scenarios: [id], platform });
    const plan = planDesktopExecution(selection, { platform });
    assert.deepEqual(selection.selected_scenarios, [id]);
    assert.deepEqual(selection.setup_scenarios, []);
    assert.equal(plan.session.identityBoundSession, platform === "win32");
    assert.equal(plan.session.cleanupName, platform === "win32" ? "steam-batch" : "backup-focus");
    assert.deepEqual(plan.build.cliFeatures, []);
    assert.deepEqual(plan.build.qualificationFeatures, ["qualification-fixtures"]);
    assert.equal(plan.fixtures.owned, true);
    assert.equal(plan.fixtures.steam, true);
    assert.deepEqual(selection.prerequisites, [
      "desktop",
      "owned-fixture",
      "native-dialog",
      "steam-fixture",
    ]);
    assert.deepEqual(selection.host_resources, [
      "native-desktop",
      "keyboard-pointer",
      "native-dialog",
    ]);
    // Calibrated for hosted Steam review/apply operations (#4879).
    assert.equal(desktopHarnessDeadlineMs(selection), 600000);
  }
  for (const [other, cleanupName] of [
    ["native-reviewed-backup-restore-and-delete", "backup-review"],
    ["native-game-update-review", "game-update-review"],
    ["native-retained-contract-repair-state", "retained-contract-repair"],
    ["native-reviewed-source-reference-removal", "source-reference-removal"],
    ["native-backup-delete-focus", "backup-focus"],
  ] as const) {
    for (const scenarios of [
      [id, other],
      [other, id],
    ]) {
      const plan = planDesktopExecution(resolveDesktopSelection({ scenarios, platform: "win32" }), {
        platform: "win32",
      });
      assert.equal(plan.session.identityBoundSession, true);
      assert.equal(plan.session.cleanupName, cleanupName);
    }
  }
});

void test("retained rollback repair requires identity-bound cleanup without changing its deadline", () => {
  const selection = resolveDesktopSelection({
    scenarios: ["native-retained-contract-repair-state"],
    platform: "win32",
  });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.session.cleanupName, "retained-contract-repair");
  assert.equal(desktopHarnessDeadlineMs(selection), 180000);
});

void test("retained rollback Linux coverage keeps its existing portable session", () => {
  const selection = resolveDesktopSelection({
    scenarios: ["native-retained-contract-repair-state"],
    platform: "linux",
  });
  const plan = planDesktopExecution(selection, { platform: "linux" });
  assert.deepEqual(selection.selected_scenarios, ["native-retained-contract-repair-state"]);
  assert.equal(plan.session.identityBoundSession, false);
  assert.equal(plan.session.cleanupName, "backup-focus");
  assert.equal(desktopHarnessDeadlineMs(selection), 180000);
});

void test("coordinator consumes supplied order and obtains browser at each invocation", async () => {
  const plan = planDesktopExecution(
    resolveDesktopSelection({ profile: "full", platform: "win32" }),
  );
  const trace = ["workspaceRefreshScenario", "qualificationHistoryScenario"];
  let browser = "first";
  let confirmationCalls = 0;
  const context = {
    invoke() {},
    scenario() {},
    library: "library",
    output: "output",
    artifacts: [],
    inputs: [],
    installFixture: {},
    restartApplication() {},
    cli: "cli",
    tool: "tool",
    interruptApplication() {},
    closeApplication() {},
    captureLivePreparation() {},
    chooseOwnedLibrary() {},
    chooseGameFileFolder() {},
  };
  const runtime = {
    context: () => ({ ...context, browser }),
    recordKnownGap: (gap: KnownGap) => trace.push("gap:" + gap.scenario),
    confirmNative: () => {
      confirmationCalls++;
      return () => {};
    },
  };
  const journeys: OwnedFixtureJourneys<
    ReturnType<typeof runtime.context>,
    ReturnType<typeof runtime.confirmNative>
  > = {
    install: async (c) => {
      assert.equal(c.browser, "first");
      trace.push("install");
      browser = "replacement";
    },
    selectedSetup: async (c) => {
      assert.equal(typeof c.confirmNative, "function");
      assert.equal(c.browser, "replacement");
      trace.push("selected-setup");
    },
    selectedSetupCompletion: async (c) => {
      assert.equal(c.browser, "replacement");
      assert.equal(c.restartApplication, context.restartApplication);
      assert.equal(c.chooseGameFileFolder, context.chooseGameFileFolder);
      trace.push("selected-setup-completion");
    },
    preparation: async (c) => {
      assert.equal(c.browser, "replacement");
      assert.equal(c.cli, "cli");
      assert.equal(c.tool, "tool");
      assert.equal(c.chooseOwnedLibrary, context.chooseOwnedLibrary);
      trace.push("preparation");
    },
  };
  await runOwnedFixtureJourneys({ plan, runtime }, journeys);
  trace.push("native-repeated-library-reload");
  assert.deepEqual(trace, [
    baseline.dispatch.before.split(" then ")[0],
    baseline.dispatch.before.split(" then ")[1],
    ...baseline.dispatch.families,
    baseline.dispatch.after,
  ]);
  assert.equal(confirmationCalls, 2);
  // A supplied order must be consumed verbatim, never recreated from selection.
  const reversed = { fixtureFamilies: [...plan.fixtureFamilies].reverse() };
  const reversedTrace: string[] = [];
  const dispatch = (name: keyof typeof journeys) => async () => reversedTrace.push(name);
  const handlers = {
    install: dispatch("install"),
    selectedSetup: dispatch("selectedSetup"),
    selectedSetupCompletion: dispatch("selectedSetupCompletion"),
    preparation: dispatch("preparation"),
  };
  await runOwnedFixtureJourneys({ plan: reversed, runtime }, handlers);
  assert.deepEqual(reversedTrace, [
    "preparation",
    "selectedSetupCompletion",
    "selectedSetup",
    "install",
  ]);
});

void test("coordinator preserves gap position and leaves attempt attribution to its caller", async () => {
  const selection = resolveDesktopSelection({ scenarios: ["empty-library"], platform: "win32" });
  const plan = planDesktopExecution(selection);
  const calls: ({ id: string; action: () => unknown } | KnownGap)[] = [];
  const runtime = {
    context: () => ({
      scenario: (id: string, action: () => unknown) => calls.push({ id, action }),
    }),
    confirmNative: () => () => assert.fail("No native interaction in this dispatch-only test"),
    recordKnownGap: (gap: KnownGap) => calls.push(gap),
  };
  const journeys: OwnedFixtureJourneys<
    ReturnType<typeof runtime.context>,
    ReturnType<typeof runtime.confirmNative>
  > = {
    install: async (c) =>
      c.scenario("install-progress-cancellation", () =>
        assert.fail("Attempt owner must gate this"),
      ),
    selectedSetup: async () => {},
    selectedSetupCompletion: async () => {},
    preparation: async () => assert.fail("No owned prerequisite"),
  };
  await runOwnedFixtureJourneys({ plan, runtime }, journeys);
  const first = calls[0];
  assert(first && "id" in first);
  assert.equal(first.id, "install-progress-cancellation");
  await assert.rejects(
    runOwnedFixtureJourneys(
      { plan: { fixtureFamilies: [{ family: "unknown" }] }, runtime },
      journeys,
    ),
    /Unknown owned fixture family/,
  );
});

void test("harness hashes preserved inputs and the current planner/coordinator bytes", async (t) => {
  const root = fileURLToPath(new URL("../", import.meta.url));
  const selection = resolveDesktopSelection({ profile: "smoke", platform: process.platform });
  const values = Object.fromEntries(
    Object.keys(executableNames).map((name) => [name, process.execPath]),
  );
  const output = await mkdtemp(path.join(os.tmpdir(), "pcv-harness-inputs-"));
  t.after(() => rm(output, { recursive: true, force: true }));
  const { inputs } = await observeDesktopHarnessInputs({
    custody: null,
    capture: {
      root,
      values: { ...values, app: process.execPath },
      plan: planDesktopExecution(selection),
      output,
      revision: "a".repeat(40),
    },
  });
  const expectedFiles = planDesktopExecution(selection).receiptInputs.map((input) =>
    input.kind === "file" ? path.join(root, input.path) : process.execPath,
  );
  expectedFiles.push(
    ...[
      "scripts/desktop-execution-plan.mts",
      "apps/desktop/scripts/desktop-owned-fixture-journeys.mts",
      "apps/desktop/scripts/desktop-owned-ipc-probe.mts",
    ].map((file: string) => path.join(root, file)),
  );
  assert(Array.isArray(inputs));
  const capturedInputs: unknown[] = inputs;
  assert.equal(capturedInputs.length, expectedFiles.length);
  for (const [index, file] of expectedFiles.entries())
    assert.deepEqual(capturedInputs[index], await fileIdentity(file));
});

void test("preliminary selected setup is standalone, identity-bound and excluded from historical runs", () => {
  const id = "native-preliminary-selected-setup";
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.deepEqual(selection.selected_scenarios, [id]);
  assert.deepEqual(selection.setup_scenarios, []);
  assert.equal(plan.fixtures.preliminaryJourney, true);
  assert.equal(plan.fixtures.preliminarySetupJourney, true);
  assert.equal(plan.fixtures.sourceJourney, true);
  assert.equal(plan.fixtures.completionJourney, false);
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.session.cleanupName, "preliminary-selected-setup");
  assert.equal(desktopHarnessDeadlineMs(selection), 180000);
  assert.equal(
    plan.receiptInputs.filter((input) => input.path?.endsWith("desktop-source-dialog-test.mts"))
      .length,
    1,
  );
  assert.throws(() => resolveDesktopSelection({ scenarios: [id], platform: "linux" }), /Windows/);
  assert.throws(
    () =>
      resolveDesktopSelection({
        scenarios: [id, "native-preliminary-source-review"],
        platform: "win32",
      }),
    /standalone/,
  );
});

function baselinePlatform(value: string): NodeJS.Platform {
  if (value === "win32" || value === "linux" || value === "darwin") return value;
  assert.fail(`Unexpected baseline platform ${value}`);
}
function executableName(name: string) {
  const entry = Object.entries(executableNames).find(([key]) => key === name);
  assert(entry);
  return entry[1];
}
function familyMembers(plan: ReturnType<typeof planDesktopExecution>, family: string) {
  const entry = plan.fixtureFamilies.find((item) => item.family === family);
  assert(entry?.members);
  return entry.members;
}

function receiptFilePath(input: import("./native-helper-dependencies.mts").ReceiptInput) {
  assert(input.kind === "file");
  return input.path;
}

void test("standing source-return fixture is isolated and retains both observer sources", () => {
  const id = "native-standing-setup-source-return";
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.deepEqual(selection.setup_scenarios, []);
  assert.equal(plan.fixtures.sourceJourney, true);
  assert.equal(plan.fixtures.completionJourney, false);
  assert.equal(plan.fixtures.holdFirstDownload, false);
  assert.equal(plan.session.identityBoundSession, true);
  assert.ok(plan.build.cliFeatures.includes("portcove-core/qualification-fixtures"));
  const verification = buildDesktopVerifyPlan({
    selection,
    paths: { output_root: path.resolve("out"), target_directory: path.resolve("target") },
    drivers: null,
    source: { revision: "a".repeat(40), clean: true },
    packages: { ready: false },
  });
  assert.ok(verification.paths.cli, "Prelaunch standing registration needs the built CLI");
  assert.ok(verification.paths.owned_probe);
  for (const phase of ["scenario-context-preflight", "cli-build", "owned-probe-build"])
    assert.ok(verification.phases.includes(phase));
  for (const name of ["preparation-cli", "preparation-tool"])
    assert.ok(
      plan.receiptInputs.some((input) => input.kind === "executable" && input.name === name),
    );
  assert.equal(desktopHarnessDeadlineMs(selection), 600_000);
  for (const name of ["desktop-standing-setup-test.mts", "desktop-standing-pass-observer.mts"])
    assert.equal(
      plan.receiptInputs.filter((input) => input.kind === "file" && input.path.endsWith(name))
        .length,
      1,
    );
  for (const platform of ["linux", "darwin"] as const)
    assert.throws(() => resolveDesktopSelection({ scenarios: [id], platform }), /Windows/);
  assert.throws(
    () => resolveDesktopSelection({ scenarios: [id, "empty-library"], platform: "win32" }),
    /standalone/,
  );
  for (const profile of ["smoke", "full"])
    assert.ok(
      !resolveDesktopSelection({ profile, platform: "win32" }).selected_scenarios.includes(id),
    );
});

void test("standing fixture restoration permits only its exact stopped-session restart", async () => {
  const source = await readFile(
    new URL("../apps/desktop/scripts/desktop-test.mts", import.meta.url),
    "utf8",
  );
  const start = source.indexOf("function requiresReadOnlyRestart(");
  const end = source.indexOf("async function restartApplication(", start);
  assert.ok(start >= 0 && end > start);
  const check = (platform: string, ids: string[], name: string) =>
    runInNewContext(
      `${source.slice(start, end)}; requiresReadOnlyRestart(${JSON.stringify(name)}, false)`,
      {
        process: { platform },
        selection: { selected_scenarios: ids },
        preferencesRecoverySession: false,
        hostPublicationSession: false,
        reviewedWorkflowSession: false,
        interruptedPreparationSession: false,
      },
    );
  const id = "native-standing-setup-source-return";
  assert.equal(check("win32", [id], "standing-original-return"), false);
  assert.equal(check("win32", [id], "standing-retained"), true);
  assert.equal(check("linux", [id], "standing-original-return"), true);
  assert.equal(check("win32", [id, "empty-library"], "standing-original-return"), true);
  assert.equal(
    check("win32", ["native-reviewed-discovery-setup-batch"], "standing-original-return"),
    true,
  );
});

function standingObserverSnapshot(value: unknown) {
  assert.ok(isRecord(value) && Array.isArray(value.samples));
  const raw: unknown[] = value.samples;
  const samples = raw.map((sample) => {
    assert.ok(isRecord(sample));
    assert.equal(typeof sample.complete, "boolean");
    return sample;
  });
  assert.equal(typeof value.omitted, "number");
  return { samples, omitted: value.omitted };
}

void test("standing observer preserves actual fetch Promise, receiver, arguments and Response", async () => {
  const target = "http://ipc.localhost/run_standing_setup";
  const payload = { already_running: false, assessments: [], batches: [], failures: [] };
  const response = new Response(JSON.stringify(payload));
  const returned = Promise.resolve(response);
  const calls: { receiver: unknown; args: unknown[] }[] = [];
  const original = function (this: unknown, ...args: unknown[]) {
    calls.push({ receiver: this, args });
    return returned;
  };
  const runtime = { fetch: original, __TAURI_INTERNALS__: { convertFileSrc: () => target } };
  const execute = (fn: () => unknown) =>
    runInNewContext(`(${fn.toString()})()`, { window: runtime, URL });
  execute(installStandingPassObserver);
  const input = new URL(target);
  const init = { method: "POST", body: "original args" };
  assert.equal(runtime.fetch(input, init), returned);
  assert.equal(calls[0]?.receiver, runtime);
  assert.equal(calls[0]?.args[0], input);
  assert.equal(calls[0]?.args[1], init);
  assert.equal(await returned, response);
  assert.deepEqual(JSON.parse(await response.text()), payload);
  const deadline = Date.now() + 5_000;
  let observed = standingObserverSnapshot(execute(readStandingPassObservations));
  while (!observed.samples[0]?.complete) {
    assert.ok(Date.now() < deadline, "Cloned response observation must finish");
    await new Promise((resolve) => setTimeout(resolve, 5));
    observed = standingObserverSnapshot(execute(readStandingPassObservations));
  }
  assert.deepEqual(JSON.parse(JSON.stringify(observed)), {
    samples: [{ complete: true, value: payload }],
    omitted: 0,
  });
  assert.equal(execute(restoreStandingPassObserver), true);
  assert.equal(runtime.fetch, original);
});

void test("standing observer forwards rejection and bounds samples without dropping native calls", async () => {
  const target = "http://ipc.localhost/run_standing_setup";
  const failure = new Error("Native refusal");
  let count = 0;
  const original = (...args: unknown[]) => {
    assert.ok(args.length >= 1);
    count++;
    return Promise.reject(failure);
  };
  const runtime = { fetch: original, __TAURI_INTERNALS__: { convertFileSrc: () => target } };
  const execute = (fn: () => unknown) =>
    runInNewContext(`(${fn.toString()})()`, { window: runtime, URL });
  execute(installStandingPassObserver);
  for (let index = 0; index < 17; index++)
    await assert.rejects(runtime.fetch(target), (error) => error === failure);
  await assert.rejects(
    runtime.fetch("http://ipc.localhost/get_statuses"),
    (error) => error === failure,
  );
  assert.equal(count, 18);
  const observed = standingObserverSnapshot(execute(readStandingPassObservations));
  assert.equal(observed.samples.length, 16);
  assert.equal(observed.omitted, 1);
  assert.ok(observed.samples.every((sample) => sample.complete && sample.error));
  const replacement = () => Promise.reject(failure);
  runtime.fetch = replacement;
  assert.throws(() => execute(restoreStandingPassObserver), /lost fetch ownership/);
  assert.equal(runtime.fetch, replacement);
});

void test("native large review retains source/CLI custody on both supported desktop platforms", () => {
  const id = "native-large-discovery-setup-review";
  for (const platform of ["win32", "linux"] as const) {
    const selection = resolveDesktopSelection({ scenarios: [id], platform });
    const plan = planDesktopExecution(selection, { platform });
    assert.deepEqual(selection.setup_scenarios, []);
    assert.equal(plan.fixtures.sourceJourney, true);
    assert.equal(plan.fixtures.owned, true);
    assert.equal(plan.session.identityBoundSession, true);
    assert.equal(desktopHarnessDeadlineMs(selection), 600_000);
    assert.deepEqual(
      plan.fixtureFamilies
        .filter((entry) => entry.family && entry.members.length)
        .map((entry) => entry.family),
      ["selected-setup"],
    );
    for (const name of ["preparation-cli", "preparation-tool"])
      assert.ok(
        plan.receiptInputs.some((input) => input.kind === "executable" && input.name === name),
      );
    const verification = buildDesktopVerifyPlan({
      selection,
      paths: { output_root: path.resolve("out"), target_directory: path.resolve("target") },
      drivers: null,
      source: { revision: "a".repeat(40), clean: true },
      packages: { ready: false },
    });
    assert.ok(verification.paths.cli);
    assert.ok(verification.phases.includes("cli-build"));
    assert.throws(
      () => resolveDesktopSelection({ scenarios: [id, "empty-library"], platform }),
      /standalone/,
    );
    for (const profile of ["smoke", "full"])
      assert.ok(!resolveDesktopSelection({ profile, platform }).selected_scenarios.includes(id));
  }
  assert.throws(
    () => resolveDesktopSelection({ scenarios: [id], platform: "darwin" }),
    /Windows\/Linux/,
  );
});

void test("large review enters the actual ordinary Linux session route without an optional binding", async () => {
  const source = await readFile(
    new URL("../apps/desktop/scripts/desktop-test.mts", import.meta.url),
    "utf8",
  );
  const start = source.indexOf("const linuxSelectedSession =");
  const end = source.indexOf("const linuxPublication =", start);
  assert.ok(start >= 0 && end > start);
  const selected = (platform: string, scenarios: string[], linuxBinding: unknown = null) =>
    runInNewContext(`${source.slice(start, end)}; linuxSelectedSession`, {
      process: { platform },
      selection: { selected_scenarios: scenarios },
      linuxBinding,
    });
  assert.equal(selected("linux", ["native-large-discovery-setup-review"]), true);
  assert.equal(selected("win32", ["native-large-discovery-setup-review"]), false);
  assert.equal(selected("linux", ["empty-library"]), false);
  assert.equal(selected("linux", ["native-reviewed-discovery-setup-batch"]), false);
  assert.equal(selected("linux", ["native-saved-folder-selected-setup"]), true);
});

void test("reviewed discovery batch is standalone, fixture-scoped and positively supervised", () => {
  const id = "native-reviewed-discovery-setup-batch";
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.deepEqual(selection.setup_scenarios, []);
  assert.equal(plan.fixtures.sourceJourney, true);
  assert.equal(plan.fixtures.completionJourney, false);
  assert.equal(plan.fixtures.holdFirstDownload, false);
  assert.equal(plan.session.identityBoundSession, true);
  assert.ok(plan.build.cliFeatures.includes("portcove-core/qualification-fixtures"));
  const verification = buildDesktopVerifyPlan({
    selection,
    paths: { output_root: path.resolve("out"), target_directory: path.resolve("target") },
    drivers: null,
    source: { revision: "a".repeat(40), clean: true },
    packages: { ready: false },
  });
  assert.ok(verification.paths.cli, "Prelaunch source registration needs the built CLI");
  assert.ok(verification.paths.owned_probe);
  for (const phase of ["scenario-context-preflight", "cli-build", "owned-probe-build"])
    assert.ok(verification.phases.includes(phase));
  for (const name of ["preparation-cli", "preparation-tool"])
    assert.ok(
      plan.receiptInputs.some((input) => input.kind === "executable" && input.name === name),
    );
  assert.equal(
    plan.receiptInputs.filter(
      (input) => input.kind === "file" && input.path.endsWith("desktop-setup-batch-test.mts"),
    ).length,
    1,
  );
  assert.deepEqual(
    plan.fixtureFamilies
      .filter((entry) => entry.family && entry.members.length)
      .map((entry) => entry.family),
    ["selected-setup"],
  );
  for (const platform of ["linux", "darwin"] as const)
    assert.throws(() => resolveDesktopSelection({ scenarios: [id], platform }), /Windows/);
  assert.throws(
    () => resolveDesktopSelection({ scenarios: [id, "empty-library"], platform: "win32" }),
    /standalone/,
  );
  for (const profile of ["smoke", "full"])
    assert.ok(
      !resolveDesktopSelection({ profile, platform: "win32" }).selected_scenarios.includes(id),
    );
});

void test("main journey dispatch permits smoke without setup inputs but rejects selected missing inputs", async () => {
  const source = await readFile(
    new URL("../apps/desktop/scripts/desktop-test.mts", import.meta.url),
    "utf8",
  );
  const start = source.indexOf("const selectedFixtureFamilies =");
  const end = source.indexOf(
    '    if (selection.selected_scenarios.includes("native-repeated-library-reload"))',
    start,
  );
  assert.ok(start >= 0 && end > start, "read the production dispatch and input guards");
  const run = async (selection: DesktopSelection) => {
    const executionPlan = planDesktopExecution(selection);
    const noop = async () => {};
    const calls: string[] = [];
    await runInNewContext(`(async()=>{${source.slice(start, end)}})()`, {
      runOwnedFixtureJourneys,
      executionPlan,
      selection,
      driverBrowser: () => ({}),
      invoke: noop,
      scenario: noop,
      library: "owned-library",
      output: "owned-output",
      artifacts: [],
      inputs: [],
      installFixture: {},
      restartApplication: noop,
      values: {},
      interruptApplication: noop,
      closeApplication: noop,
      captureLivePreparation: noop,
      process: { platform: "win32" },
      nativeGameFileFolderPicker: () => undefined,
      application: "inert.exe",
      ownedSession: {},
      nativeConfirmation: () => undefined,
      checks: [],
      required: (value: unknown) => {
        assert.ok(value !== null && value !== undefined, "Required scenario input missing");
        return value;
      },
      installScenarios: async () => {
        calls.push("install");
      },
      selectedSetupScenario: () => assert.fail("Selected setup must validate missing CLI first"),
      selectedSetupCompletionScenario: () =>
        assert.fail("Selected completion must validate missing CLI first"),
      preparationScenarios: () =>
        assert.fail("Selected preparation must validate missing CLI first"),
    });
    return calls;
  };
  assert.deepEqual(await run(resolveDesktopSelection({ profile: "smoke", platform: "win32" })), [
    "install",
  ]);
  for (const id of [
    "native-saved-folder-selected-setup",
    "native-selected-setup-completion",
    "native-preparation-review-and-play",
  ])
    await assert.rejects(
      run(resolveDesktopSelection({ scenarios: [id], platform: "win32" })),
      /Required scenario input missing/,
    );
});

void test("Linux interruption is standalone, production-featured and retains namespace source custody", () => {
  const id = "native-linux-interrupted-preparation";
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "linux" });
  assert.deepEqual(selection.selected_scenarios, [id]);
  assert.deepEqual(selection.setup_scenarios, []);
  const plan = planDesktopExecution(selection, { platform: "linux" });
  assert.deepEqual(plan.build.qualificationFeatures, []);
  assert.deepEqual(plan.build.cliFeatures, []);
  for (const name of ["desktop-linux-native-session.mts", "native-linux-init.mts"])
    assert.ok(plan.receiptInputs.some((input) => input.path === `apps/desktop/scripts/${name}`));
  assert.throws(() => resolveDesktopSelection({ scenarios: [id], platform: "win32" }), /Linux/);
  assert.throws(
    () => resolveDesktopSelection({ scenarios: [id, "empty-library"], platform: "linux" }),
    /standalone/,
  );
  for (const profile of ["smoke", "full"])
    assert.ok(
      !resolveDesktopSelection({ profile, platform: "linux" }).selected_scenarios.includes(id),
    );
});

void test("publication checkpoint waits for the observed clock and keeps the full exit margin", () => {
  const entry = new URL(
    "../apps/desktop/scripts/desktop-host-publication-test.mts",
    import.meta.url,
  );
  runDesktopModuleFixture(
    entry,
    `
    const {checkpointClockReady}=await import(entry);
    const marker={entered_unix_ms:1001,deadline_unix_ms:50000};
    assert.equal(checkpointClockReady(marker,1000),false);
    assert.equal(checkpointClockReady(marker,1001),true);
    assert.equal(checkpointClockReady(marker,19999),true);
    assert.throws(()=>checkpointClockReady(marker,20000),/remaining/);
    assert.throws(()=>checkpointClockReady({...marker, entered_unix_ms:"1001"},1001),/entry timestamp/);
    assert.throws(()=>checkpointClockReady({...marker, deadline_unix_ms:1000},1001),/deadline/);
  `,
  );
});

void test("publication redirected backup containment accepts Windows path aliases and rejects escapes", () => {
  const entry = new URL(
    "../apps/desktop/scripts/desktop-host-publication-test.mts",
    import.meta.url,
  );
  const program = `
    import path from 'node:path';
    const {recordRedirectedPublicationWrite}=await import(entry);
    const destination=String.raw\`E:\\owned\\published-move-destination\`;
    const child=path.win32.join(destination,'backups','port','backup-id');
    const run=async(root,candidate,canonicalCandidate=candidate)=>{
      const observations=[],result={};
      try{
        await recordRedirectedPublicationWrite(result,root,candidate,{paths:path.win32,read:async(value)=>{
          observations.push(value);return value===root?root:canonicalCandidate;
        }});
      } finally {
        assert.deepEqual(observations,[root,candidate]);
        assert.deepEqual(result.redirected_write_realpaths,{destination:root,backup:canonicalCandidate});
      }
      return result;
    };
    for(const root of [destination,path.win32.toNamespacedPath(destination)]){
      for(const candidate of [child,path.win32.toNamespacedPath(child)])await run(root,candidate);
      for(const candidate of [destination,String.raw\`E:\\owned\\published-move-destination-other\\backup\`,String.raw\`E:\\owned\\outside\\backup\`,String.raw\`H:\\outside\\backup\`])
        for(const value of [candidate,path.win32.toNamespacedPath(candidate)])await assert.rejects(run(root,value));
      await assert.rejects(run(root,child,String.raw\`H:\\outside\\backup\`));
    }
  `;
  runDesktopModuleFixture(entry, program);
  runDesktopModuleFixture(entry, program, {
    exportName: "recordRedirectedPublicationWrite",
    variant: "aliased",
  });
  assert.throws(() =>
    runDesktopModuleFixture(entry, program, {
      exportName: "recordRedirectedPublicationWrite",
      variant: "wrong-export",
    }),
  );
});

void test("publication import readback derives the expected payload from physical Windows aliases", () => {
  const entry = new URL(
    "../apps/desktop/scripts/desktop-host-publication-test.mts",
    import.meta.url,
  );
  const program = `
    import path from 'node:path';
    const {assertPublicationImportReadback}=await import(entry);
    const destination=String.raw\`E:\\owned\\published-move-destination\`;
    const importRoot=String.raw\`E:\\owned\\published-import-destination\`;
    const suffix=path.win32.join('versions','port','payload'),child=path.win32.join(destination,suffix);
    const imported=path.win32.toNamespacedPath(path.win32.join(importRoot,suffix));
    const run=async(exported,actual=imported)=>{
      const observations=[];
      try{await assertPublicationImportReadback(destination,exported,importRoot,actual,{paths:path.win32,read:async(value)=>{observations.push(value);return value;}});}
      finally{assert.deepEqual(observations,[destination,exported]);}
    };
    await run(child);await run(path.win32.toNamespacedPath(child));
    for(const escaped of [destination,String.raw\`E:\\owned\\published-move-destination-other\\payload\`,String.raw\`H:\\outside\\payload\`])await assert.rejects(run(escaped));
    await assert.rejects(run(child,String.raw\`E:\\owned\\wrong-import\\payload\`));
    // Containment must reject even when the unsafe derived import happens to match.
    await assert.rejects(run(destination,importRoot));
    for(const escaped of [String.raw\`E:\\owned\\published-move-destination-other\\payload\`,String.raw\`H:\\outside\\payload\`]){
      const relative=path.win32.relative(path.win32.toNamespacedPath(destination),path.win32.toNamespacedPath(escaped));
      await assert.rejects(run(escaped,path.win32.join(importRoot,relative)));
    }
  `;
  runDesktopModuleFixture(entry, program);
  runDesktopModuleFixture(entry, program, {
    exportName: "assertPublicationImportReadback",
    variant: "aliased",
  });
  assert.throws(() =>
    runDesktopModuleFixture(entry, program, {
      exportName: "assertPublicationImportReadback",
      variant: "wrong-export",
    }),
  );
});

void test("native enlargement observations bind their statically imported helper exactly once", () => {
  const helper = "apps/desktop/scripts/native-enlargement.mts";
  for (const platform of ["win32", "linux", "darwin"] as const)
    for (const profile of ["smoke", "presentation", "full"])
      assert.equal(
        planDesktopExecution(resolveDesktopSelection({ platform, profile }), {
          platform,
        }).receiptInputs.filter((input) => input.kind === "file" && input.path === helper).length,
        1,
        platform + "/" + profile,
      );
});

void test("listener callback bytes follow their owning scenario source exactly once", () => {
  const parent = "apps/desktop/scripts/desktop-listener-lifetime-test.mts";
  const helper = "apps/desktop/scripts/desktop-listener-lifetime-probe.mts";
  for (const platform of ["win32", "linux", "darwin"] as const)
    for (const options of [
      { profile: "smoke" },
      { profile: "presentation" },
      { profile: "full" },
      { scenarios: ["native-late-listener-disposal"] },
      { scenarios: ["native-rejected-listener-registration"] },
    ]) {
      if ("scenarios" in options && platform !== "win32") {
        assert.throws(
          () => resolveDesktopSelection({ ...options, platform }),
          /Operation listener qualification requires one standalone Windows scenario/u,
        );
        continue;
      }
      const inputs = planDesktopExecution(resolveDesktopSelection({ ...options, platform }), {
        platform,
      }).receiptInputs;
      const parentIndex = inputs.findIndex(
        (input) => input.kind === "file" && input.path === parent,
      );
      const helpers = inputs.filter((input) => input.kind === "file" && input.path === helper);
      assert.equal(helpers.length, parentIndex < 0 ? 0 : 1);
      if (parentIndex >= 0) assert.equal(inputs[parentIndex + 1]?.path, helper);
    }
});

void test("acquisition qualification is isolated, builds the owned probe and passes real native authority only to its install journey", async () => {
  for (const platform of ["linux", "darwin"] as const)
    assert.throws(
      () =>
        resolveDesktopSelection({ scenarios: ["native-update-acquisition-lifecycle"], platform }),
      /standalone Windows/,
    );
  assert.throws(
    () =>
      resolveDesktopSelection({
        scenarios: ["native-update-acquisition-lifecycle", "keyboard-layout"],
        platform: "win32",
      }),
    /standalone Windows/,
  );
  const selection = resolveDesktopSelection({
    scenarios: ["native-update-acquisition-lifecycle"],
    platform: "win32",
  });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.deepEqual(selection.setup_scenarios, ["install-commit-refresh-recovery"]);
  assert.equal(plan.fixtures.acquisitionJourney, true);
  assert.equal(plan.fixtures.install, true);
  assert.equal(plan.fixtures.owned, true);
  assert.equal(plan.fixtures.completionJourney, false);
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(desktopHarnessDeadlineMs(selection), 1_200_000);
  assert.ok(
    plan.receiptInputs.some(
      (input) =>
        input.kind === "file" &&
        input.path === "crates/portcove-core/src/testdata/host_tool_probe.rs.txt",
    ),
  );
  const marker = { capture() {}, observe() {} };
  const confirm = () => {};
  let called = false;
  await runOwnedFixtureJourneys(
    {
      plan,
      runtime: {
        context: () => ({
          browser: "owned",
          invoke() {},
          scenario() {},
          library: "owned-library",
          output: "owned-output",
          artifacts: [],
          inputs: [],
          installFixture: {},
          restartApplication() {},
          ownedGameProcess: marker,
        }),
        confirmNative: () => confirm,
        recordKnownGap: () =>
          assert.fail("No acceptance gaps may be substituted for this scenario"),
      },
    },
    {
      install: async (context) => {
        called = true;
        assert.equal(context.ownedGameProcess, marker);
        assert.equal(context.confirmNative, confirm);
      },
      selectedSetup: async () => {},
      selectedSetupCompletion: async () => {},
      preparation: async () => {},
    },
  );
  assert.equal(called, true);
});

void test("organization restart retains normal builds and requires owned host exit custody", () => {
  const id = "native-library-organization-restart";
  const platform = "win32";
  const selection = resolveDesktopSelection({ scenarios: [id], platform });
  const plan = planDesktopExecution(selection, { platform });
  assert.deepEqual(selection.setup_scenarios, []);
  assert.deepEqual(selection.prerequisites, ["desktop", "owned-fixture"]);
  assert.deepEqual(selection.host_resources, ["native-desktop", "keyboard-pointer"]);
  assert.deepEqual(plan.build.qualificationFeatures, []);
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.session.cleanupName, "organization-restart");
  assert.equal(plan.fixtures.owned, true);
  assert.equal(plan.fixtures.steam, false);
  assert.ok(familyMembers(plan, "preparation").some((member) => member.id === id));
  for (const unsupported of ["linux", "darwin"] as const)
    assert.throws(
      () => resolveDesktopSelection({ scenarios: [id], platform: unsupported }),
      /requires Windows/,
    );
  const combined = planDesktopExecution(
    resolveDesktopSelection({
      scenarios: [id, "native-backup-delete-focus"],
      platform: "win32",
    }),
    { platform: "win32" },
  );
  assert.equal(combined.session.cleanupName, "backup-focus");
});

void test("game-first choice retains normal builds, its consumed inputs and existing restart custody", () => {
  const id = "native-game-first-choice-and-restart";
  const platform = "win32";
  const selection = resolveDesktopSelection({ scenarios: [id], platform });
  const plan = planDesktopExecution(selection, { platform });
  assert.deepEqual(plan.build.cliFeatures, []);
  assert.deepEqual(plan.build.qualificationFeatures, []);
  assert.equal(plan.fixtures.owned, true);
  assert.equal(plan.fixtures.install, false);
  assert.equal(plan.fixtures.steam, false);
  assert.equal(plan.session.reviewedWorkflowSession, true);
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.session.cleanupName, "native-review");
  assert.deepEqual(familyMembers(plan, "preparation"), [{ id, role: "selected" }]);
  for (const input of [
    "apps/desktop/scripts/desktop-game-first-test.mts",
    "apps/desktop/src/interface-size-controller.ts",
  ]) {
    assert.equal(
      plan.receiptInputs.filter((entry) => entry.kind === "file" && entry.path === input).length,
      1,
    );
    // The preparation owner imports this module for all selections. Retain the
    // actual loaded dependency even where the game-first scenario is unselected.
    for (const profile of ["smoke", "presentation", "full"])
      assert.equal(
        planDesktopExecution(resolveDesktopSelection({ profile, platform }), {
          platform,
        }).receiptInputs.filter((entry) => entry.kind === "file" && entry.path === input).length,
        1,
      );
  }
});

void test("fixed Windows presentation and sizing retain normal builds with positive exit custody", () => {
  for (const options of [{ profile: "presentation" }, { scenarios: ["native-interface-size"] }]) {
    const selection = resolveDesktopSelection({ ...options, platform: "win32" });
    const plan = planDesktopExecution(selection, { platform: "win32" });
    assert.equal(plan.session.identityBoundSession, true);
    assert.equal(plan.session.cleanupName, "presentation");
    assert.deepEqual(plan.build.qualificationFeatures, []);
    assert.equal(plan.fixtures.owned, false);
    assert.equal(plan.fixtures.steam, false);
  }
  for (const platform of ["linux", "darwin"] as const) {
    const selection = resolveDesktopSelection({ profile: "presentation", platform });
    assert.equal(planDesktopExecution(selection, { platform }).session.identityBoundSession, false);
  }
  const singleKeyboard = resolveDesktopSelection({
    scenarios: ["keyboard-layout"],
    platform: "win32",
  });
  assert.equal(
    planDesktopExecution(singleKeyboard, { platform: "win32" }).session.identityBoundSession,
    false,
  );
});

void test("Windows interrupted preparation uses positive exit custody without qualification builds", () => {
  for (const scenarios of [
    ["native-interrupted-preparation-recovery"],
    ["native-preparation-cancellation", "native-interrupted-preparation-recovery"],
  ]) {
    const plan = planDesktopExecution(resolveDesktopSelection({ scenarios, platform: "win32" }), {
      platform: "win32",
    });
    assert.equal(plan.session.identityBoundSession, true);
    assert.equal(plan.session.cleanupName, "preparation-recovery");
    assert.deepEqual(plan.build.qualificationFeatures, []);
    assert.equal(plan.fixtures.steam, false);
  }
  const cancellationOnly = planDesktopExecution(
    resolveDesktopSelection({ scenarios: ["native-preparation-cancellation"], platform: "win32" }),
    { platform: "win32" },
  );
  assert.equal(cancellationOnly.session.identityBoundSession, false);
});

void test("remaining reviewed Windows workflows use existing positive exit custody", () => {
  for (const id of [
    "install-progress-cancellation",
    "native-reviewed-existing-install-copy",
    "native-library-move-invalidates-prior-reviews",
    "native-contextual-cli-handoff",
    "native-library-layout",
    "native-staged-update-composition",
    "native-local-artwork-picker-and-recovery",
    "native-artwork-catalog-correction",
    "appearance-restart",
    "native-workspace-refresh-recovery",
  ]) {
    for (const platform of ["win32", "darwin", "linux"] as const) {
      const selection = resolveDesktopSelection({ scenarios: [id], platform });
      const plan = planDesktopExecution(selection, { platform });
      assert.equal(plan.session.reviewedWorkflowSession, platform === "win32");
      assert.equal(plan.session.identityBoundSession, platform === "win32");
      assert.equal(
        plan.session.cleanupName,
        platform === "win32" ? "native-review" : "backup-focus",
      );
    }
  }
  const combined = planDesktopExecution(
    resolveDesktopSelection({
      scenarios: ["native-library-layout", "native-game-update-review"],
      platform: "win32",
    }),
    { platform: "win32" },
  );
  assert.equal(combined.session.reviewedWorkflowSession, true);
  assert.equal(combined.session.cleanupName, "game-update-review");
});

void test("recovery copy and restore bind the exact seeded artwork input", () => {
  for (const scenario of [
    "native-library-recovery-bundle",
    "native-library-recovery-interruption",
  ]) {
    const plan = planDesktopExecution(
      resolveDesktopSelection({ scenarios: [scenario], platform: "win32" }),
      { platform: "win32" },
    );
    assert.equal(
      plan.receiptInputs.some(
        (input) =>
          input.kind === "file" &&
          input.path === "apps/desktop/scripts/testdata/catalog-artwork-red.jpg",
      ),
      scenario === "native-library-recovery-bundle",
    );
  }
});

void test("Linux recovery binds the owned folder picker and the ordinary app inputs", () => {
  const id = "native-library-recovery-bundle";
  const plan = planDesktopExecution(
    resolveDesktopSelection({ scenarios: [id], platform: "linux" }),
    {
      platform: "linux",
    },
  );
  assert.deepEqual(plan.build.cliFeatures, []);
  assert.deepEqual(plan.build.qualificationFeatures, []);
  assert.ok(plan.selection.host_resources.includes("native-dialog"));
  assert.deepEqual(plan.fixtureFamilies.find(({ family }) => family === "preparation")?.members, [
    { id, role: "selected" },
  ]);
  for (const name of ["native-linux-folder-picker.py", "testdata/catalog-artwork-red.jpg"]) {
    assert.ok(
      plan.receiptInputs.some(
        (input) => input.kind === "file" && input.path === `apps/desktop/scripts/${name}`,
      ),
    );
  }
});

void test("local artwork owns its exact private catalog fixture without enabling fixture CLI", () => {
  const id = "native-local-artwork-picker-and-recovery";
  const selections = [
    resolveDesktopSelection({ scenarios: [id], platform: "win32" }),
    resolveDesktopSelection({ profile: "artwork", platform: "win32" }),
    resolveDesktopHarnessSelection(parseDesktopHarnessOptions(["--artwork-only"]).values),
  ];
  for (const selection of selections) {
    const plan = planDesktopExecution(selection, { platform: "win32" });
    assert.deepEqual(selection.selected_scenarios, [id]);
    assert.deepEqual(selection.setup_scenarios, []);
    assert.ok(selection.prerequisites.includes("install-fixture"));
    assert.ok(selection.prerequisites.includes("native-dialog"));
    assert.equal(plan.fixtures.install, true);
    assert.equal(plan.fixtures.owned, true);
    assert.ok(
      plan.receiptInputs.some(
        (input) =>
          input.kind === "file" &&
          input.path === "apps/desktop/scripts/desktop-install-fixture.mts",
      ),
    );
    assert.deepEqual(plan.build.qualificationFeatures, ["qualification-fixtures"]);
    assert.deepEqual(plan.build.cliFeatures, []);
    assert.equal(plan.session.reviewedWorkflowSession, true);
    assert.equal(plan.session.identityBoundSession, true);
  }
  for (const scenarios of [["empty-library"], ["native-artwork-catalog-correction"]]) {
    const plan = planDesktopExecution(resolveDesktopSelection({ scenarios, platform: "win32" }), {
      platform: "win32",
    });
    assert.equal(plan.fixtures.install, false);
    assert.deepEqual(plan.build.qualificationFeatures, []);
  }
});

void test("Picori private-input selection captures the normal CLI and every supplied byte without fixture authority", () => {
  const id = "native-game-first-installed-picori";
  const flags = [
    "game-first-inputs",
    "game-first-source",
    "game-first-runtime",
    "game-first-shapes",
    "game-first-logic",
    "game-first-archive",
  ];
  const args = [
    "--scenario",
    id,
    "--preparation-cli",
    "/cli.exe",
    ...flags.flatMap((flag) => [`--${flag}`, `/${flag}`]),
  ];
  const { values } = parseDesktopHarnessOptions(args);
  assert.equal(values["game-first-operator-observation"], false);
  assert.equal(
    parseDesktopHarnessOptions([...args, "--game-first-operator-observation"]).values[
      "game-first-operator-observation"
    ],
    true,
  );
  if (process.platform === "win32") {
    const resolved = resolveDesktopHarnessSelection(values);
    assert.deepEqual(resolved.selected_scenarios, [id]);
  }
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.equal(plan.fixtures.owned, false);
  assert.equal(plan.fixtures.install, false);
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.session.cleanupName, "game-first-installed-picori");
  assert.deepEqual(plan.build.qualificationFeatures, []);
  assert.deepEqual(plan.build.cliFeatures, []);
  assert.ok(
    plan.receiptInputs.some(
      (input) => input.kind === "executable" && input.name === "preparation-cli",
    ),
  );
  assert.ok(
    !plan.receiptInputs.some(
      (input) => input.kind === "executable" && input.name === "preparation-tool",
    ),
  );
  assert.equal(
    plan.receiptInputs.filter(
      (input) =>
        input.kind === "file" &&
        input.path === "apps/desktop/scripts/desktop-runtime-exit-observation.mts",
    ).length,
    1,
  );
  assert.throws(
    () =>
      resolveDesktopHarnessSelection(
        parseDesktopHarnessOptions([
          "--scenario",
          "empty-library",
          "--game-first-operator-observation",
        ]).values,
      ),
    /exact standalone/u,
  );
  for (const flag of flags)
    assert.equal(
      plan.receiptInputs.filter((input) => input.kind === "argument-file" && input.name === flag)
        .length,
      1,
    );
  assert.throws(
    () =>
      resolveDesktopHarnessSelection(
        parseDesktopHarnessOptions(args.filter((_, index) => index < args.length - 2)).values,
      ),
    /requires --game-first-archive/u,
  );
  assert.throws(
    () =>
      resolveDesktopHarnessSelection(
        parseDesktopHarnessOptions([...args, "--preparation-tool", "/probe.exe"]).values,
      ),
    /without a fixture tool/u,
  );
  assert.throws(
    () =>
      resolveDesktopHarnessSelection(
        parseDesktopHarnessOptions([
          "--scenario",
          "empty-library",
          "--game-first-inputs",
          "/metadata",
        ]).values,
      ),
    /exact standalone/u,
  );
});

void test("MM selection binds only its normal CLI and exact private inputs", () => {
  const id = "native-game-first-installed-mm";
  const args = [
    "--scenario",
    id,
    "--preparation-cli",
    "/cli.exe",
    "--game-first-mm-inputs",
    "/metadata",
    "--game-first-mm-source",
    "/source",
    "--game-first-operator-observation",
  ];
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.equal(plan.fixtures.owned, false);
  assert.equal(plan.fixtures.install, false);
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.session.cleanupName, "game-first-installed-mm");
  assert.deepEqual(plan.build.qualificationFeatures, []);
  assert.deepEqual(plan.build.cliFeatures, []);
  assert.ok(
    plan.receiptInputs.some(
      (input) => input.kind === "executable" && input.name === "preparation-cli",
    ),
  );
  assert.ok(
    !plan.receiptInputs.some(
      (input) => input.kind === "executable" && input.name === "preparation-tool",
    ),
  );
  for (const name of ["game-first-mm-inputs", "game-first-mm-source"])
    assert.equal(
      plan.receiptInputs.filter((input) => input.kind === "argument-file" && input.name === name)
        .length,
      1,
    );
  for (const file of [
    "desktop-game-first-installed-mm-test.mts",
    "desktop-game-first-installed-test.mts",
    "desktop-runtime-exit-observation.mts",
  ])
    assert.equal(
      plan.receiptInputs.filter(
        (input) => input.kind === "file" && input.path === `apps/desktop/scripts/${file}`,
      ).length,
      1,
    );
  const resolve = (values: string[]) =>
    resolveDesktopHarnessSelection(parseDesktopHarnessOptions(values).values);
  if (process.platform === "win32") assert.deepEqual(resolve(args).selected_scenarios, [id]);
  assert.throws(() => resolve(args.slice(0, -1)), /requires --game-first-operator-observation/u);
  assert.throws(
    () =>
      resolve(args.filter((value) => value !== "--game-first-mm-source" && value !== "/source")),
    /requires --game-first-mm-source/u,
  );
  assert.throws(
    () => resolve([...args, "--preparation-tool", "/probe"]),
    /without a fixture tool/u,
  );
  assert.throws(
    () => resolve([...args, "--game-first-source", "/mixed"]),
    /cannot consume Picori/u,
  );
  assert.throws(
    () => resolve(["--scenario", "empty-library", "--game-first-mm-source", "/source"]),
    /exact standalone/u,
  );
});

void test("standing setup keeps both restart inventories separate from final cleanup", async () => {
  const source = await readFile(
    new URL("../apps/desktop/scripts/desktop-test.mts", import.meta.url),
    "utf8",
  );
  const start = source.indexOf("function requiresReadOnlyRestart(");
  const end = source.indexOf("// Interrupt only this harness", start);
  assert.ok(start >= 0 && end > start);
  const names: string[] = [];
  const restoreOriginal = async () => {};
  const context = {
    assert,
    process: { platform: "win32" },
    selection: { selected_scenarios: ["native-standing-setup-source-return"] },
    linuxSelectedSession: false,
    historySession: false,
    preferencesRecoverySession: false,
    savedLibraryRecoverySession: false,
    hostPublicationSession: false,
    identityBoundSession: true,
    interruptedPreparationSession: false,
    reviewedWorkflowSession: false,
    executionPlan: { fixtures: { acquisitionJourney: false } },
    cleanupName: "backup-focus",
    captureBackupFocusCleanup: (name: string) => {
      names.push(name);
      return "owned-inventory";
    },
    readFile: async () => "{}",
    readNativeProcessSnapshot: (value: unknown) => value,
    validateBackupFocusInventory: () => {},
    stopBackupFocusDriver: () => {},
    connect: () => {},
    driverBrowser: () => {},
    ownedSession: {
      restart: async ({ capture, prepare }: { capture: () => Promise<void>; prepare: unknown }) => {
        assert.equal(prepare, names.length === 0 ? restoreOriginal : undefined);
        await capture();
        return "restarted";
      },
    },
  };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.restart = restartApplication;`, context);
  const restart: unknown = Reflect.get(context, "restart");
  assert.ok(typeof restart === "function");
  assert.equal(
    await Reflect.apply(restart, undefined, ["standing-original-return", restoreOriginal]),
    "restarted",
  );
  assert.equal(await Reflect.apply(restart, undefined, ["standing-retained"]), "restarted");
  await assert.rejects(async () => {
    await Reflect.apply(restart, undefined, ["standing-retained", restoreOriginal]);
  }, /Identity-bound restart cannot rewrite fixture state/u);
  context.captureBackupFocusCleanup(context.cleanupName);
  assert.deepEqual(names, ["standing-original-return", "standing-retained", "backup-focus"]);
  assert.equal(new Set(names).size, 3, "All session inventories must remain exclusive");
});

void test("batch restart preserves its inventory separately from final session cleanup", async () => {
  const source = await readFile(
    new URL("../apps/desktop/scripts/desktop-test.mts", import.meta.url),
    "utf8",
  );
  const start = source.indexOf("async function restartApplication(");
  const end = source.indexOf("// Interrupt only this harness", start);
  assert.ok(start >= 0 && end > start);
  for (const scenario of ["native-reviewed-discovery-setup-batch", "native-backup-delete-focus"]) {
    const names: string[] = [];
    const context = {
      assert,
      process: { platform: "win32" },
      selection: { selected_scenarios: [scenario] },
      linuxSelectedSession: false,
      historySession: false,
      savedLibraryRecoverySession: false,
      hostPublicationSession: false,
      identityBoundSession: true,
      interruptedPreparationSession: false,
      reviewedWorkflowSession: false,
      executionPlan: { fixtures: { acquisitionJourney: false } },
      cleanupName: "backup-focus",
      requiresReadOnlyRestart: () => true,
      captureBackupFocusCleanup: (name: string) => {
        names.push(name);
        return "owned-inventory";
      },
      readFile: async () => "{}",
      readNativeProcessSnapshot: (value: unknown) => value,
      validateBackupFocusInventory: () => {},
      stopBackupFocusDriver: () => {},
      connect: () => {},
      driverBrowser: () => {},
      ownedSession: {
        restart: async ({
          capture,
          prepare,
        }: {
          capture: () => Promise<void>;
          prepare: unknown;
        }) => {
          assert.equal(prepare, undefined);
          await capture();
          return "restarted";
        },
      },
    };
    runInNewContext(
      `${source.slice(start, end)}\nglobalThis.restart = restartApplication;`,
      context,
    );
    const restart: unknown = Reflect.get(context, "restart");
    assert.ok(typeof restart === "function");
    assert.equal(await Reflect.apply(restart, undefined, ["native-batch-retained"]), "restarted");
    assert.deepEqual(names, [
      scenario === "native-reviewed-discovery-setup-batch"
        ? "native-batch-retained"
        : "backup-focus",
    ]);
    if (scenario === "native-reviewed-discovery-setup-batch") {
      context.captureBackupFocusCleanup(context.cleanupName);
      assert.equal(
        new Set(names).size,
        2,
        "restart and final inventory paths must remain distinct",
      );
    }
  }
});

void test("secondary panel presentation keeps isolated Windows custody and complete inputs", () => {
  const id = "native-secondary-panel-presentation";
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.deepEqual(selection.selected_scenarios, [id]);
  assert.deepEqual(selection.setup_scenarios, ["native-preparation-review-and-play"]);
  assert.ok(selection.prerequisites.includes("native-dialog"));
  assert.ok(selection.host_resources.includes("native-dialog"));
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.session.cleanupName, "native-review");
  assert.equal(plan.fixtures.owned, true);
  assert.deepEqual(plan.build.cliFeatures, []);
  assert.deepEqual(plan.build.qualificationFeatures, []);
  assert.equal(desktopHarnessDeadlineMs(selection), 600_000);
  const preparation = plan.fixtureFamilies.find((family) => family.family === "preparation");
  assert.ok(preparation?.members?.some((member) => member.id === id && member.role === "selected"));
  for (const file of [
    "desktop-secondary-panels-test.mts",
    "desktop-secondary-panels-probe.mts",
    "desktop-secondary-panels-fixture.mts",
  ])
    assert.ok(plan.receiptInputs.some((input) => input.path === `apps/desktop/scripts/${file}`));
  assert.throws(
    () => resolveDesktopSelection({ scenarios: [id, "empty-library"], platform: "win32" }),
    /standalone/,
  );
  for (const platform of ["linux", "darwin"] as const)
    assert.throws(() => resolveDesktopSelection({ scenarios: [id], platform }), /Windows/);
  assert.deepEqual(
    resolveDesktopSelection({ scenarios: [id, id], platform: "win32" }).selected_scenarios,
    [id],
  );
});

void test("reviewed screenshot observation binds the embedded listing source", () => {
  const source = "crates/portcove-core/catalog/listings.json";
  const plan = planDesktopExecution(
    resolveDesktopSelection({
      scenarios: ["native-reviewed-screenshot-display"],
      platform: "win32",
    }),
    { platform: "win32" },
  );
  assert.equal(
    plan.receiptInputs.filter((input) => input.kind === "file" && input.path === source).length,
    1,
  );
});

void test("game-first production relationship expectations have selected-only immutable custody", () => {
  const fixtures = [
    "scripts/fixtures/game-first-catalog-relationships.json",
    "crates/portcove-core/catalog/catalog.json",
    "crates/portcove-core/catalog/listings.json",
  ];
  const selected = planDesktopExecution(
    resolveDesktopSelection({
      scenarios: ["native-game-first-choice-and-restart"],
      platform: "win32",
    }),
    { platform: "win32" },
  );
  const smoke = planDesktopExecution(
    resolveDesktopSelection({ profile: "smoke", platform: "win32" }),
    { platform: "win32" },
  );
  for (const fixture of fixtures) {
    assert.equal(
      selected.receiptInputs.filter((input) => input.kind === "file" && input.path === fixture)
        .length,
      1,
    );
    assert.equal(
      smoke.receiptInputs.filter((input) => input.kind === "file" && input.path === fixture).length,
      0,
    );
  }
});

void test("normal package catalog readback retains reviewed fixture and oracle without changing execution authority", async (t) => {
  const selection = resolveDesktopSelection({
    scenarios: ["native-normal-package-webview-boundary"],
    platform: "win32",
  });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  const sources = [
    "scripts/fixtures/game-first-catalog-relationships.json",
    "apps/desktop/scripts/desktop-game-first-test.mts",
    "crates/portcove-core/catalog/catalog.json",
    "crates/portcove-core/catalog/listings.json",
  ];
  for (const source of sources) {
    const inputs = plan.receiptInputs.filter(
      (input) => input.kind === "file" && input.path === source,
    );
    assert.equal(inputs.length, 1, source);
    assert.ok(Object.isFrozen(inputs[0]), source);
  }
  assert.deepEqual(selection.setup_scenarios, []);
  assert.deepEqual(plan.build.qualificationFeatures, []);
  assert.deepEqual(plan.build.cliFeatures, []);
  assert.equal(plan.fixtures.install, false);
  assert.equal(plan.fixtures.owned, false);
  assert.equal(plan.session.normalPackageSession, true);
  assert.equal(plan.session.identityBoundSession, true);
  assert.equal(plan.session.cleanupName, "normal-package-boundary");
  const parent = path.join(os.homedir(), ".portcove-test-fixtures");
  await mkdir(parent, { recursive: true, mode: 0o700 });
  const directory = await mkdtemp(path.join(parent, "portcove-package-catalog-custody-"));
  t.after(() => rm(directory, { recursive: true, force: true }));
  for (const source of sources) {
    const file = path.join(directory, source);
    await mkdir(path.dirname(file), { recursive: true });
    await writeFile(file, await readFile(new URL(`../${source}`, import.meta.url)));
  }
  const output = path.join(directory, "output");
  await mkdir(output);
  const captured = await captureDesktopReceiptInputs({
    root: directory,
    values: { app: process.execPath },
    plan: {
      receiptInputs: plan.receiptInputs.filter(
        (input) => input.kind === "file" && sources.includes(input.path),
      ),
      selection,
    },
    output,
    revision: "a".repeat(40),
    retainedRoot: path.join(directory, "retained"),
    // The helper-dependency suite owns declaration-graph validation.
    validate: async () => [],
  });
  const retained = captured.map((input) => {
    assert.ok("retained" in input);
    return input;
  });
  await verifyConsumedInputs(retained);
  for (const source of sources) {
    const file = path.join(directory, source);
    const original = await readFile(file);
    const changed = Buffer.from(original);
    changed[0] = changed[0] === 65 ? 66 : 65;
    await writeFile(file, changed);
    await assert.rejects(
      verifyConsumedInputs(retained),
      /Live execution input changed after capture/u,
    );
    await writeFile(file, original);
    await verifyConsumedInputs(retained);
  }
});

void test("keyboard layout follows the actual native viewport after a minimum-width clamp", async () => {
  const source = await readFile(
    new URL("../apps/desktop/scripts/desktop-test.mts", import.meta.url),
    "utf8",
  );
  const start = source.indexOf("    // Native window minimums may clamp this request.");
  const end = source.indexOf('    await selectPrimaryNavigation(browser, "Settings");', start);
  assert.ok(start > 0 && end > start);
  const journey = source.slice(start, end);
  const run = async (width: number, triggerVisible: boolean) => {
    const calls: string[] = [];
    let receipt = "";
    const browser = {
      manage: () => ({
        window: () => ({
          setRect: async () => calls.push("resize"),
          getRect: async () => ({ width, height: 640 }),
        }),
      }),
      findElement: () => ({ click: async () => calls.push("open drawer") }),
      wait: async (value: unknown) => value,
    };
    await runInNewContext(`(async () => {${journey}})()`, {
      browser,
      assert,
      path,
      output: "/owned-output",
      artifacts: [],
      desktopNavigation: "desktop",
      drawerNavigation: "drawer",
      verifySidebarLabels: async (scope: string) => calls.push(scope),
      writeFile: async (_file: string, value: string) => {
        receipt = value;
      },
      By: { css: (value: string) => value },
      until: {
        elementLocated: (value: unknown) => value,
        elementIsVisible: (value: unknown) => value,
      },
      executeBrowserScript: async (_browser: unknown, observe: () => unknown) =>
        runInNewContext(`(${observe.toString()})()`, {
          window: {
            innerWidth: width,
            innerHeight: 640,
            matchMedia: () => ({ matches: width < 672 }),
          },
          document: {
            querySelector: () => ({ getClientRects: () => (triggerVisible ? [{}] : []) }),
          },
        }),
    });
    const parsed: unknown = JSON.parse(receipt);
    assert.ok(isRecord(parsed));
    assert.ok(isRecord(parsed.actual_window) && isRecord(parsed.requested_window));
    assert.equal(typeof parsed.compact_navigation, "string");
    return {
      calls,
      actualWidth: parsed.actual_window.width,
      requestedWidth: parsed.requested_window.width,
      compactNavigation: String(parsed.compact_navigation),
    };
  };
  const clamped = await run(960, false);
  assert.deepEqual(clamped.calls, ["resize", "desktop"]);
  assert.equal(clamped.actualWidth, 960);
  assert.equal(clamped.requestedWidth, 640);
  assert.match(clamped.compactNavigation, /^not-exercised:/u);
  const compact = await run(640, true);
  assert.deepEqual(compact.calls, ["resize", "open drawer", "drawer", "desktop"]);
  assert.equal(compact.compactNavigation, "required");
  await assert.rejects(run(640, false), /actual responsive breakpoint/u);
  await assert.rejects(run(960, true), /actual responsive breakpoint/u);
});

void test("native keyboard replacement releases modifiers before separate text delivery", async () => {
  const source = await readFile(
    new URL("../apps/desktop/scripts/desktop-review-controls.mts", import.meta.url),
    "utf8",
  );
  const start = source.indexOf("export async function replaceKeyboardText(");
  const end = source.indexOf("\n}\n", start);
  assert.ok(start >= 0 && end > start);
  const run = async (platform: string, text: string, failRelease = false) => {
    const calls: unknown[] = [];
    let modifierHeld = false;
    const actions = {
      keyDown: (key: string) => {
        calls.push(["down", key]);
        modifierHeld = true;
        return actions;
      },
      sendKeys: (key: string) => {
        calls.push(["action-key", key]);
        return actions;
      },
      keyUp: (key: string) => {
        calls.push(["up", key]);
        return actions;
      },
      perform: async () => {
        if (failRelease) throw new Error("modifier release failed");
        modifierHeld = false;
        calls.push("released");
      },
    };
    await runInNewContext(
      `${source.slice(start, end + 2).replace("export ", "")}
replaceKeyboardText(browser, element, text)`,
      {
        browser: { actions: () => actions },
        element: {
          sendKeys: async (...keys: string[]) => {
            assert.equal(modifierHeld, false, "text must not be sent with a held modifier");
            assert.equal(keys.length, 1, "Backspace and plain text require separate commands");
            calls.push(["element-key", ...keys]);
          },
        },
        text,
        process: { platform },
        Key: { COMMAND: "command", CONTROL: "control", BACK_SPACE: "backspace" },
        clickVisible: async () => calls.push("visible-click"),
      },
    );
    return calls;
  };
  for (const platform of ["linux", "win32", "darwin"]) {
    const modifier = platform === "darwin" ? "command" : "control";
    const prefix = [
      "visible-click",
      ["down", modifier],
      ["action-key", "a"],
      ["up", modifier],
      "released",
      ["element-key", "backspace"],
    ];
    assert.deepEqual(await run(platform, "prior catalog query"), [
      ...prefix,
      ["element-key", "prior catalog query"],
    ]);
    assert.deepEqual(await run(platform, ""), prefix);
  }
  await assert.rejects(run("linux", "must not be typed", true), /modifier release failed/u);
});

void test("managed copy result binds the real Windows fixture and identity-bound cleanup", () => {
  const id = "native-managed-copy-result";
  const selection = resolveDesktopSelection({ scenarios: [id], platform: "win32" });
  const plan = planDesktopExecution(selection, { platform: "win32" });
  assert.deepEqual(selection.selected_scenarios, [id]);
  assert.deepEqual(selection.setup_scenarios, []);
  assert.equal(plan.fixtures.managedCopyJourney, true);
  assert.equal(plan.fixtures.owned, true);
  assert.equal(plan.session.identityBoundSession, true);
  assert.deepEqual(plan.build.cliFeatures, ["portcove-core/qualification-fixtures"]);
  assert.deepEqual(plan.build.qualificationFeatures, ["qualification-fixtures"]);
  assert.equal(desktopHarnessDeadlineMs(selection), 600_000);
  assert.ok(
    plan.receiptInputs.some(
      ({ kind, path }) =>
        kind === "file" && path === "apps/desktop/scripts/desktop-install-test.mts",
    ),
  );
  for (const profile of ["smoke", "full", "presentation"])
    assert.ok(
      !resolveDesktopSelection({ profile, platform: "win32" }).selected_scenarios.includes(id),
    );
  assert.throws(
    () => resolveDesktopSelection({ scenarios: [id, "empty-library"], platform: "win32" }),
    /standalone/,
  );
  assert.throws(() => resolveDesktopSelection({ scenarios: [id], platform: "linux" }), /Windows/);
});
