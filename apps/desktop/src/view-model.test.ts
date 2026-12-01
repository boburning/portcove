import { fixtureValue, installedLaunchStatus } from "./test-fixtures";
import { portDefinition, portStatus, sourceProfile } from "./test-fixtures";
import { describe, expect, it } from "vite-plus/test";
import type {
  ActivityRecord,
  InstallRecord,
  PortDefinition,
  PortStatus,
  ReadinessBlocker,
} from "./types";
import {
  activityHistoryPreview,
  currentUpdateSnapshot,
  errorText,
  filterOptions,
  filterPorts,
  indexStatuses,
  hasUnconfirmedLaunchInput,
  continueActionPresentation,
  mostRecentPort,
  portReadiness,
  progressPresentation,
  activityPresentationState,
  requiredSourceNeeds,
  summarizeLibrary,
} from "./view-model";

it("does not turn current bytes or missing legacy assessment into confirmed compatibility", () => {
  const status = portStatus();
  status.readiness = { launchable: true, pending_setup: false, blockers: [], source: "current" };
  expect(hasUnconfirmedLaunchInput(status)).toBe(true);
  const assessment: NonNullable<NonNullable<PortStatus["readiness"]>["source_assessment"]> = {
    health: "current",
    classification: {
      state: "recognized",
      identity: { game_id: "game", variant_id: "edition", representation_id: "raw" },
    },
    contract: { state: "supported", contract_id: "reviewed-release" },
    admission: { state: "admitted", mode: "exact_identity" },
    evidence: [],
  };
  status.readiness.source_assessment = assessment;
  expect(hasUnconfirmedLaunchInput(status)).toBe(false);
  status.readiness.source_assessment = {
    ...assessment,
    contract: { state: "unreviewed_for_release" },
  };
  expect(hasUnconfirmedLaunchInput(status)).toBe(true);
  status.readiness.source_assessment = { ...assessment, health: "changed" };
  expect(hasUnconfirmedLaunchInput(status)).toBe(true);
  status.readiness.source_assessment = { ...assessment, admission: { state: "not_evaluated" } };
  expect(hasUnconfirmedLaunchInput(status)).toBe(true);
  status.readiness = { launchable: true, pending_setup: false, blockers: [] };
  expect(hasUnconfirmedLaunchInput(status)).toBe(false);
  expect(
    hasUnconfirmedLaunchInput(status, { ...portDefinition(), source_profile: "required" }),
  ).toBe(true);
});

it("uses actual Continue action labels for the current runtime state", () => {
  const definition = portDefinition();
  const status: PortStatus = {
    ...portStatus(),
    successful_launches: 2,
    readiness: { launchable: true, pending_setup: false, blockers: [] },
  };
  expect(continueActionPresentation(definition, status, false).label).toBe("Continue playing");
  expect(continueActionPresentation(definition, status, true).label).toBe("Review launch");
  expect(continueActionPresentation(definition, undefined, false).label).toBe("Review launch");
  expect(
    continueActionPresentation(
      definition,
      { ...status, readiness: { launchable: true, pending_setup: true, blockers: [] } },
      false,
    ).label,
  ).toBe("Launch to finish setup");
  expect(
    continueActionPresentation({ ...definition, source_profile: "required" }, status, false).label,
  ).toBe("Try launch");
});

it("does not inherit managed source requirements for a user-selected installation", () => {
  const definition = { ...portDefinition(), source_profile: sourceProfile().id };
  const status: PortStatus = {
    ...portStatus(),
    external_runtime: {
      id: "user-selected",
      port_id: definition.id,
      path: "/player/game",
      executable: "/player/game/run",
      platform: "linux-x86-64",
      version: "user-managed",
      registered_at: 1,
      archive_sha256: "",
      immutable_tree_sha256: "",
      user_selected: { arguments: [] },
    },
    readiness: { launchable: true, blockers: [], pending_setup: false },
  };
  expect(hasUnconfirmedLaunchInput(status, definition)).toBe(false);
  expect(
    requiredSourceNeeds([definition], [sourceProfile()], new Map([[definition.id, status]]), []),
  ).toEqual([]);
});

const port = (id: string, channels: PortDefinition["channels"]): PortDefinition => ({
  ...portDefinition(),
  id,
  name: id === "alpha" ? "Alpha Port" : "Beta Port",
  summary: `${id} summary`,
  project_url: `https://example.com/${id}`,
  support_tier: fixtureValue(channels[0], "channels[0]"),
  channels,
  platforms: ["windows-x86-64"],
  adapter: "staged-source-portable",
  persistent_paths: ["save"],
  upstream_status: "active",
  automated_tested_platforms: [],
  manually_validated_platforms: [],
  release: portDefinition().release,
  executable_hints: {},
});
const installRecord = (overrides: Partial<InstallRecord> = {}): InstallRecord => ({
  id: "1",
  port_id: "alpha",
  version: "1.0",
  path: "alpha/1.0",
  channel: "stable",
  installed_at: 1,
  verified: true,
  staged: false,
  artifact: { asset_name: "alpha.zip", sha256: "b".repeat(64), size: 1 },
  manifest_sha256: "c".repeat(64),
  selected_executable: "alpha.exe",
  runtime: null,
  ...overrides,
});

describe("catalog view model", () => {
  const ports = [port("alpha", ["stable"]), port("beta", ["beta", "rolling"])];
  const status: PortStatus = {
    ...portStatus(),
    port_id: "alpha",
    channel: "stable",
    update_policy: "notify",
    active: installRecord(),
    readiness: { launchable: true, blockers: [], pending_setup: false },
  };

  it("uses a stable fallback for an unknown operation identity", () => {
    for (const operation of ["future-operation", "constructor", "__proto__"])
      expect(progressPresentation(undefined, operation)).toEqual({
        label: "Working",
        detail: "Progress total not yet known.",
      });
  });

  it("does not re-truncate core-protected attention and recovery activities", () => {
    const record = (id: string, status: ActivityRecord["status"]): ActivityRecord => ({
      id,
      operation: "install",
      target_kind: "port",
      target_id: "alpha",
      status,
      message: null,
      failure: null,
      started_at: Number(id.replace("activity-", "")),
      finished_at: status === "running" ? null : 1,
      cancellation: null,
    });
    const activities = Array.from({ length: 12 }, (_, index) =>
      record(`activity-${12 - index}`, "succeeded"),
    );

    expect(activityHistoryPreview(activities).map(({ id }) => id)).not.toContain("activity-2");
    expect(
      activityHistoryPreview(activities, Date.now() / 1000, ["activity-2", "activity-1"]).map(
        ({ id }) => id,
      ),
    ).toEqual([
      "activity-12",
      "activity-11",
      "activity-10",
      "activity-9",
      "activity-8",
      "activity-7",
      "activity-6",
      "activity-5",
      "activity-2",
      "activity-1",
    ]);
  });

  it("indexes statuses and restricts the library to installed ports", () => {
    const statuses = indexStatuses([status]);
    expect(statuses.get("alpha")).toEqual(status);
    expect(filterPorts(ports, statuses, "library", "all", "").map((value) => value.id)).toEqual([
      "alpha",
    ]);
  });

  it("sorts recently played first and orders never-played games by title", () => {
    const named = (id: string, title: string): PortDefinition => ({
      ...portDefinition(),
      id,
      presentation: { ...portDefinition().presentation!, original_game_title: title },
    });
    const entries = [
      named("zeta", "Zeta Quest"),
      named("alpha", "Alpha Run"),
      named("mid", "Middle Isle"),
      named("old", "Old Voyage"),
    ];
    const statuses = indexStatuses(
      entries.map((port) => ({
        ...installedLaunchStatus(),
        port_id: port.id,
        last_launched_at: port.id === "mid" ? 200 : port.id === "old" ? 100 : null,
      })),
    );
    expect(
      filterPorts(entries, statuses, "library", "all", "", "recent").map(({ id }) => id),
    ).toEqual(["mid", "old", "alpha", "zeta"]);
  });

  it("combines declared platform and installation method in one query", () => {
    const linux = {
      ...fixtureValue(ports[1], "ports[1]"),
      platforms: ["linux-x86-64"] as PortDefinition["platforms"],
      presentation: {
        installation_method: "user-prepared-runtime" as const,
        source_requirements: [],
        saves_and_settings: "portcove-managed" as const,
      },
    };
    expect(
      filterPorts(
        [fixtureValue(ports[0], "ports[0]"), linux],
        new Map(),
        "catalog",
        {
          version: 1,
          platforms: ["linux-x86-64"],
          installationMethods: ["user-prepared-runtime"],
        },
        "",
      ).map(({ id }) => id),
    ).toEqual(["beta"]);
  });

  it("retains search and sorting while using explicit selected-library query context", () => {
    const structured = { version: 1, membership: ["in-library"] };
    expect(filterPorts(ports, indexStatuses([status]), "catalog", structured, "")).toEqual([]);
    expect(
      filterPorts(ports, indexStatuses([status]), "catalog", structured, "ALPHA", "name", {
        library: { id: "selected-library", statuses: indexStatuses([status]) },
      }).map(({ id }) => id),
    ).toEqual(["alpha"]);
    expect(filterPorts(ports, new Map(), "catalog", { version: 2 }, "")).toEqual([]);
  });

  it("uses one selected library snapshot for membership, visibility and sorting", () => {
    const libraryA = indexStatuses([status]);
    const libraryB = indexStatuses([
      { ...status, port_id: "beta", active: installRecord({ port_id: "beta" }) },
    ]);
    const context = { library: { id: "library-b", statuses: libraryB } };
    expect(
      filterPorts(
        ports,
        libraryA,
        "library",
        {
          version: 1,
          membership: ["in-library"],
        },
        "",
        "catalog",
        context,
      ).map(({ id }) => id),
    ).toEqual(["beta"]);
    expect(
      filterPorts(ports, libraryA, "catalog", { version: 1 }, "", "installed-first", context).map(
        ({ id }) => id,
      ),
    ).toEqual(["beta", "alpha"]);
    expect(filterPorts(ports, libraryA, "library", "all", "").map(({ id }) => id)).toEqual([
      "alpha",
    ]);
  });

  it("combines channel and text filters", () => {
    expect(
      filterPorts(ports, new Map(), "catalog", "rolling", "BETA").map((value) => value.id),
    ).toEqual(["beta"]);
  });

  it("keeps catalog order by default and sorts names or installed ports with stable ties", () => {
    const unordered = [
      { ...port("zeta", ["stable"]), name: "Zeta" },
      { ...port("alpha", ["stable"]), name: "Alpha" },
      { ...port("alpha-two", ["stable"]), name: "alpha" },
      { ...port("beta", ["stable"]), name: "Beta" },
    ];
    const statuses = indexStatuses([{ ...status, port_id: "beta" }]);
    const ids = (sort: "catalog" | "name" | "installed-first") =>
      filterPorts(unordered, statuses, "catalog", "all", "", sort).map((item) => item.id);
    expect(ids("catalog")).toEqual(["zeta", "alpha", "alpha-two", "beta"]);
    expect(ids("name")).toEqual(["alpha", "alpha-two", "beta", "zeta"]);
    expect(ids("installed-first")).toEqual(["beta", "zeta", "alpha", "alpha-two"]);
    expect(
      filterPorts(unordered, statuses, "catalog", "all", "alpha", "name").map((item) => item.id),
    ).toEqual(["alpha", "alpha-two"]);
    expect(unordered.map((item) => item.id)).toEqual(["zeta", "alpha", "alpha-two", "beta"]);
  });

  it("sorts names lexically with stable accent and case ties in both directions", () => {
    const unordered = [
      { ...port("eclair-accent", ["stable"]), name: "Éclair" },
      { ...port("game-two", ["stable"]), name: "Game 2" },
      { ...port("eclair-upper", ["stable"]), name: "ECLAIR" },
      { ...port("game-ten", ["stable"]), name: "Game 10" },
      { ...port("eclair-lower", ["stable"]), name: "eclair" },
    ];
    const ids = (sort: "name" | "name-desc") =>
      filterPorts(unordered, new Map(), "catalog", "all", "", sort).map(({ id }) => id);
    expect(ids("name")).toEqual([
      "eclair-accent",
      "eclair-upper",
      "eclair-lower",
      "game-ten",
      "game-two",
    ]);
    expect(ids("name-desc")).toEqual([
      "game-two",
      "game-ten",
      "eclair-accent",
      "eclair-upper",
      "eclair-lower",
    ]);
  });

  it("searches the visible installation method without indexing the internal adapter id", () => {
    const searchable = {
      ...fixtureValue(ports[0], "ports[0]"),
      presentation: {
        installation_method: "staged-game-files" as const,
        source_requirements: [],
        saves_and_settings: "portcove-managed" as const,
      },
    };

    expect(
      filterPorts([searchable], new Map(), "catalog", "all", "prepared game files").map(
        (value) => value.id,
      ),
    ).toEqual(["alpha"]);
    expect(
      filterPorts([searchable], new Map(), "catalog", "all", "staged-source-portable"),
    ).toEqual([]);
  });

  it("distinguishes playable installs from missing-source setup", () => {
    const withSource = { ...fixtureValue(ports[0], "ports[0]"), source_profile: "alpha-source" };
    const blocked: PortStatus = {
      ...status,
      readiness: {
        launchable: false,
        blockers: ["missing_source"],
        pending_setup: false,
        source: "unregistered",
      },
    };
    const statuses = indexStatuses([blocked]);
    expect(portReadiness(blocked)).toBe("source");
    expect(portReadiness(status)).toBe("ready");
    expect(
      filterPorts([withSource], statuses, "library", "setup", "").map((value) => value.id),
    ).toEqual(["alpha"]);
    expect(summarizeLibrary([withSource], statuses)).toEqual({
      installed: 1,
      ready: 0,
      needsSetup: 1,
      staged: 0,
    });
    expect(filterOptions("library")).toEqual(["all", "ready", "setup"]);
    expect(filterOptions("catalog")).toEqual(["all", "stable", "beta", "rolling"]);
  });

  it("keeps damaged installations visible in the needs-setup filter", () => {
    const damaged: PortStatus = {
      ...status,
      readiness: {
        launchable: false,
        blockers: ["invalid_installation"],
        pending_setup: false,
      },
    };
    const statuses = indexStatuses([damaged]);
    expect(portReadiness(damaged)).toBe("repair");
    expect(filterPorts(ports, statuses, "library", "setup", "").map((port) => port.id)).toEqual([
      "alpha",
    ]);
    expect(filterPorts(ports, statuses, "library", "ready", "")).toEqual([]);
    expect(summarizeLibrary(ports, statuses).needsSetup).toBe(1);
  });

  it("keeps an unchanged source with incompatible representation in source setup", () => {
    const incompatible: PortStatus = {
      ...status,
      readiness: {
        launchable: false,
        blockers: ["incompatible_source"],
        pending_setup: false,
        source: "current",
        required_source_extension: "z64",
      },
    };
    expect(portReadiness(incompatible)).toBe("source");
    const statuses = indexStatuses([incompatible]);
    expect(filterPorts(ports, statuses, "library", "ready", "")).toEqual([]);
    expect(summarizeLibrary(ports, statuses).needsSetup).toBe(1);
  });

  it("treats changed and unreadable registered bytes as setup blockers", () => {
    const changed: PortStatus = {
      ...status,
      readiness: {
        launchable: false,
        blockers: ["changed_source"],
        pending_setup: false,
        source: "changed",
        bios: "current",
      },
    };
    const unreadableBios: PortStatus = {
      ...status,
      readiness: {
        launchable: false,
        blockers: ["unreadable_bios"],
        pending_setup: false,
        source: "current",
        bios: "unreadable",
      },
    };
    expect(portReadiness(changed)).toBe("source");
    expect(portReadiness(unreadableBios)).toBe("bios");
  });

  it("keeps one-time upstream setup separate from missing sources", () => {
    const pending: PortStatus = {
      ...status,
      readiness: { launchable: true, blockers: [], pending_setup: true },
    };
    expect(portReadiness(pending)).toBe("setup");

    const blocked: PortStatus = {
      ...pending,
      readiness: {
        launchable: false,
        blockers: ["missing_source"],
        pending_setup: true,
      },
    };
    expect(portReadiness(blocked)).toBe("source");
  });

  it("selects Continue from launchable installations with successful launch history", () => {
    const beta: PortStatus = {
      ...status,
      port_id: "beta",
      last_launched_at: 20,
    };
    const alpha: PortStatus = { ...status, last_launched_at: 10 };
    expect(mostRecentPort(ports, indexStatuses([alpha, beta]))?.port.id).toBe("beta");
    expect(
      mostRecentPort(
        ports,
        indexStatuses([
          alpha,
          {
            ...beta,
            readiness: { launchable: false, blockers: ["missing_source"], pending_setup: false },
          },
        ]),
      )?.port.id,
    ).toBe("alpha");
    expect(
      mostRecentPort(
        ports,
        indexStatuses([
          { ...alpha, readiness: null },
          { ...beta, readiness: null },
        ]),
      ),
    ).toBeUndefined();
    expect(
      mostRecentPort(ports, indexStatuses([{ ...status, last_launched_at: null }])),
    ).toBeUndefined();
  });

  it("uses only update snapshots that still describe the active version and channel", () => {
    const snapshot = {
      checked_at: 10,
      check: {
        port_id: "alpha",
        channel: "stable" as const,
        installed_version: "1.0",
        installed_runtime: null,
        required_runtime: null,
        installed_artifact: status.active!.artifact,
        update_available: true,
        release: {
          published_at: null,
          version: "2.0",
          channel: "stable" as const,
          asset: {
            name: "alpha.zip",
            url: "https://example.com/alpha.zip",
            size: 1,
            sha256: "a".repeat(64),
          },
        },
      },
    };
    expect(currentUpdateSnapshot({ ...status, last_update_check: snapshot })).toEqual(snapshot);
    expect(
      currentUpdateSnapshot({
        ...status,
        active: { ...status.active!, version: "2.0" },
        last_update_check: snapshot,
      }),
    ).toBeUndefined();
    expect(
      currentUpdateSnapshot({
        ...status,
        channel: "beta",
        last_update_check: snapshot,
      }),
    ).toBeUndefined();
    expect(
      currentUpdateSnapshot({
        ...status,
        active: {
          ...status.active!,
          runtime: {
            origin: "verified_download",
            artifact: {
              asset_name: "runtime.zip",
              sha256: "d".repeat(64),
              size: 10,
            },
            archive_root: "vendor",
            target_directory: "runtime",
            executable: "bin/java",
          },
        },
        last_update_check: snapshot,
      }),
    ).toBeUndefined();
  });

  it("groups missing source and BIOS requirements for installed ports only", () => {
    const configured = [
      { ...fixtureValue(ports[0], "ports[0]"), source_profile: "shared-source" },
      {
        ...fixtureValue(ports[1], "ports[1]"),
        source_profile: "beta-source",
        bios_source_profile: "shared-source",
      },
    ];
    const statuses = indexStatuses([
      status,
      {
        ...status,
        port_id: "beta",
        active: { ...status.active!, port_id: "beta" },
      },
    ]);
    const profiles = [
      {
        ...sourceProfile(),
        id: "shared-source",
        label: "Shared original disc",
        accepted_extensions: ["chd"],
      },
      {
        ...sourceProfile(),
        id: "beta-source",
        label: "Beta cartridge",
        accepted_extensions: ["z64"],
      },
    ];
    const requirements = requiredSourceNeeds(configured, profiles, statuses, [
      {
        profile_id: "beta-source",
        path: "D:/beta.z64",
        sha256: "a",
        size: 1,
        storage_sha256: "a",
        storage_size: 1,
        updated_at: 1,
      },
    ]);

    expect(requirements).toHaveLength(1);
    expect(fixtureValue(requirements[0], "requirements[0]").profile.id).toBe("shared-source");
    expect(fixtureValue(requirements[0], "requirements[0]").requiredBy).toEqual([
      { portId: "alpha", portName: "Alpha Port", role: "Game files" },
      { portId: "beta", portName: "Beta Port", role: "BIOS" },
    ]);
  });

  it("normalizes structured and primitive errors", () => {
    expect(errorText({ code: "bad", message: "Readable", details: {} })).toBe("Readable");
    expect(errorText("failure")).toBe("failure");
  });
});

it.each([undefined, null])(
  "keeps an installed game out of Ready when the core assessment is %s",
  (readiness) => {
    const status = installedLaunchStatus(readiness);
    const launchPort = { ...portDefinition(), source_profile: "owned-source" };
    const statuses = new Map([[launchPort.id, status]]);
    expect(portReadiness(status)).toBe("unknown");
    expect(filterPorts([launchPort], statuses, "library", "ready", "")).toEqual([]);
    expect(filterPorts([launchPort], statuses, "library", "setup", "")).toEqual([launchPort]);
    expect(summarizeLibrary([launchPort], statuses)).toEqual({
      installed: 1,
      ready: 0,
      needsSetup: 1,
      staged: 0,
    });
  },
);

it.each([{ blockers: [] }, { blockers: ["future_blocker" as ReadinessBlocker] }])(
  "preserves a core launch refusal without recognized blockers: $blockers",
  ({ blockers }) => {
    const status = installedLaunchStatus({
      launchable: false,
      pending_setup: false,
      blockers,
    });
    expect(portReadiness({ ...status, staged: status.active })).toBe("blocked");
  },
);

it("names each disc-unpacking step for the player and shows unpacking bytes", () => {
  const step = (phase_id: string, unit: "bytes" | "indeterminate", completed = 0, total = 0) =>
    ({
      schema_version: 3,
      operation_id: "launch-1",
      parent_operation_id: null,
      sequence: 1,
      timestamp_ms: 1,
      operation: "launch",
      target: null,
      type: "progress",
      phase: phase_id,
      phase_id,
      unit,
      completed,
      total: unit === "bytes" ? total : null,
    }) as const;
  expect(progressPresentation(step("disc.identify", "indeterminate"), "")).toEqual({
    label: "Checking your disc image",
    detail: "Making sure it is the right game and region.",
  });
  expect(progressPresentation(step("disc.plan", "indeterminate"), "").label).toBe(
    "Reading the disc contents",
  );
  expect(progressPresentation(step("disc.free-space", "indeterminate"), "").label).toBe(
    "Checking free space",
  );
  expect(progressPresentation(step("disc.verify", "indeterminate"), "").label).toBe(
    "Verifying game files",
  );
  expect(progressPresentation(step("disc.activate", "indeterminate"), "").label).toBe(
    "Finishing game file setup",
  );
  const unpacking = progressPresentation(step("disc.extract", "bytes", 1024, 2048), "");
  expect(unpacking.label).toBe("Unpacking game files");
  expect(unpacking.detail).toBe("1.0 KiB of 2.0 KiB");
  expect(unpacking.range?.percent).toBe(50);
  // The closing event keeps the existing launch wording rather than the last disc step.
  const starting = progressPresentation(step("launch", "indeterminate"), "");
  expect(starting.label).toBe("Starting game");
  // The closing step says what is happening instead of the generic "total not yet known".
  expect(starting.detail).toBe("Opening the game now.");
});

it("formats progress from producer units independently of display wording", () => {
  const event = {
    schema_version: 3,
    operation_id: "progress",
    parent_operation_id: null,
    sequence: 1,
    timestamp_ms: 1,
    operation: "download",
    target: null,
    type: "progress",
    phase: "renamed wording",
    phase_id: "download",
    unit: "bytes",
    completed: 1024,
    total: 2048,
  } as const;
  expect(progressPresentation(event, "").detail).toBe("1.0 KiB of 2.0 KiB");
  expect(progressPresentation({ ...event, phase: "another translation" }, "")).toEqual(
    progressPresentation(event, ""),
  );
  expect(progressPresentation({ ...event, unit: "items" }, "").detail).toBe("1,024 of 2,048 items");
  expect(progressPresentation({ ...event, unit: "indeterminate" }, "").range).toBeUndefined();
  const { unit: _unit, phase_id: _phaseId, ...legacy } = event;
  expect(progressPresentation(legacy, "").detail).toBe("1,024 of 2,048");
  expect(progressPresentation({ ...event, completed: 2048 }, "").range?.percent).toBe(100);
});

it("uses Core owner observations before age and preserves terminal outcomes", () => {
  const activity: ActivityRecord = {
    id: "owned",
    operation: "install",
    target_kind: "port",
    target_id: "alpha",
    status: "running",
    message: null,
    failure: null,
    started_at: 1,
    finished_at: null,
    cancellation: null,
  };
  expect(activityPresentationState({ ...activity, liveness: "active" }, 1000000)).toBe("running");
  expect(activityPresentationState({ ...activity, liveness: "interrupted" }, 2)).toBe("unfinished");
  expect(
    activityPresentationState({ ...activity, status: "succeeded", liveness: "interrupted" }, 2),
  ).toBe("succeeded");
  expect(activityPresentationState({ ...activity, liveness: "unknown" }, 2)).toBe("running");
  expect(activityPresentationState({ ...activity, liveness: "unknown" }, 1000000)).toBe(
    "unfinished",
  );
});
