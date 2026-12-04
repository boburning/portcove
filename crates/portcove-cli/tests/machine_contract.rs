use std::{
    io::{Read, Write},
    process::{Command, Output, Stdio},
};

use serde_json::Value;

#[path = "machine_contract/preparation.rs"]
mod preparation_contract;

#[path = "machine_contract/profiles.rs"]
mod profiles;
#[path = "machine_contract/retained_builds.rs"]
mod retained_build_contract;

#[path = "machine_contract/launch.rs"]
mod launch_contract;

#[path = "machine_contract/artwork.rs"]
mod artwork_contract;

#[path = "machine_contract/self_service.rs"]
mod self_service_contract;

#[path = "machine_contract/definition_capabilities.rs"]
mod definition_capability_contract;

#[path = "machine_contract/human_presentation.rs"]
mod human_presentation;

#[path = "machine_contract/game_comparison.rs"]
mod game_comparison;

#[path = "machine_contract/update_inventory.rs"]
mod update_inventory;

#[path = "machine_contract/launcher_library.rs"]
mod launcher_library;

#[path = "machine_contract/folder_setup.rs"]
mod folder_setup;

#[path = "machine_contract/ready_notices.rs"]
mod ready_notices;

#[path = "machine_contract/listing_runtime_requirements.rs"]
mod listing_runtime_requirements;

#[path = "machine_contract/listing_manifest_like_members.rs"]
mod listing_manifest_like_members;

// Built only with this crate's `qualification-fixtures` feature; hosted CI
// runs it in a dedicated step (`fast-rust-quality`), so Core's production
// configuration keeps its ordinary test and clippy coverage.
#[cfg(feature = "qualification-fixtures")]
#[path = "machine_contract/listing_frozen_binary.rs"]
mod listing_frozen_binary_contract;

#[cfg(all(windows, feature = "qualification-fixtures"))]
#[path = "machine_contract/source_discovery.rs"]
mod source_discovery_contract;

static CAPACITY_SENSITIVE_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn startup_observations_preserve_pending_recovery_and_recovering_command_consumes_it() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("recovery-library");
    drop(portcove_core::Library::open(&library).unwrap());
    let database = rusqlite::Connection::open(library.join("portcove.sqlite3")).unwrap();
    database.execute(
        "INSERT INTO activity_history (id, operation, target_kind, target_id, status, started_at, cancellation_phase, cancellation_owner)
         VALUES ('startup-recovery-control', 'prepare', 'port', 'zelda64-recomp', 'running', 1, 'preparing', 'interrupted-worker')",
        [],
    ).unwrap();
    let state = || {
        database.query_row(
        "SELECT status, cancellation_phase, cancellation_owner, finished_at FROM activity_history WHERE id='startup-recovery-control'",
        [],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?, row.get::<_, Option<String>>(2)?, row.get::<_, Option<i64>>(3)?)),
    ).unwrap()
    };
    let pending = state();
    let sentinel = library.join("user-owned-save");
    std::fs::write(&sentinel, b"preserve user data").unwrap();
    for arguments in [
        vec![
            "--json",
            "artwork",
            "handoff",
            "zelda64-recomp",
            "--role",
            "portrait-cover",
        ],
        vec!["--json", "status"],
        vec!["launch", "show", "19c66cf0-656f-4a02-9c0b-dba89767ab4e"],
    ] {
        let output = portcove(&library, &arguments);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(state(), pending, "{arguments:?}");
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"preserve user data");
    }
    // Verification may report no installed version; constructor recovery must
    // nevertheless finish the interrupted row before dispatching that command.
    let output = portcove(&library, &["--json", "verify", "zelda64-recomp"]);
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(state().0, "failed");
    assert!(state().3.is_some());
    assert_eq!(std::fs::read(&sentinel).unwrap(), b"preserve user data");
}

#[test]
fn game_file_query_uses_core_refresh_and_truthful_operation_events() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("query-library");
    let platform = portcove_core::Platform::current().unwrap();
    let catalog = portcove_core::Catalog::embedded().unwrap();
    let port = catalog
        .ports()
        .iter()
        .filter(|port| {
            port.source_profile.is_some()
                && port.release.provider != portcove_core::ReleaseSource::UserPrepared
                && port.platforms.contains(&platform)
                && port
                    .channels
                    .contains(&portcove_core::ReleaseChannel::Stable)
        })
        // The real CLI reads the embedded catalog, so prefer the Ocarina of Time
        // shape and fall back to another source-backed port where it is not
        // offered for this host (macOS).
        .min_by_key(|port| port.source_profile.as_deref() != Some("ocarina-of-time"))
        .unwrap();
    let mut results = Vec::new();
    for mode in ["--json", "--jsonl"] {
        let output = portcove(
            &library,
            &[
                mode,
                "source",
                "query",
                &port.id,
                "--route",
                "managed-install",
            ],
        );
        assert!(output.status.success(), "{output:?}");
        let records = String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>();
        if mode == "--jsonl" {
            assert_eq!(records[0]["type"], "started");
            assert_eq!(records[0]["operation"], "verify_source");
            assert_eq!(records[1]["type"], "finished");
            assert_eq!(records[1]["result"], "succeeded");
            assert_eq!(records[0]["operation_id"], records[1]["operation_id"]);
            assert_eq!(records.len(), 3);
        } else {
            assert_eq!(records.len(), 1);
        }
        let result = records.last().unwrap();
        assert_eq!(result["schema_version"], portcove_core::API_SCHEMA_VERSION);
        assert_eq!(result["command"], "source.query");
        assert_eq!(result["data"]["routes"][0]["state"], "files_missing");
        assert_eq!(
            result["data"]["routes"][0]["reason"],
            "no_connected_registration"
        );
        results.push(result["data"]["routes"].clone());
    }
    assert_eq!(results[0], results[1]);
    let invalid = portcove(
        &library,
        &[
            "--json",
            "source",
            "query",
            &port.id,
            "--route",
            "managed-install",
            "--max-file-bytes",
            "0",
        ],
    );
    assert!(!invalid.status.success());
    assert_eq!(json_stdout(&invalid)["error"]["code"], "usage");
    let output = portcove(
        &library,
        &["source", "query", &port.id, "--route", "managed-install"],
    );
    assert!(output.status.success(), "{output:?}");
    let progress = std::str::from_utf8(&output.stderr).unwrap();
    assert_eq!(progress.lines().count(), 1);
    assert_eq!(progress, "Check saved game files\n");
    let human = std::str::from_utf8(&output.stdout).unwrap();
    assert!(human.contains("Files missing"));
    assert!(!human.contains("Ready to play"));
}

fn cli_binary() -> std::path::PathBuf {
    // Nextest remaps this path when executing an archive on another runner.
    // Cargo's compile-time path remains the fallback for cargo test.
    std::env::var_os("NEXTEST_BIN_EXE_portcove")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_portcove").into())
}

#[test]
fn consequential_help_explains_actions_and_review_arguments() {
    for (args, expected) in [
        (&["ensure", "--help"][..], "required runtime is present"),
        (&["reconcile", "--help"][..], "game update settings"),
        (
            &["activate", "--help"][..],
            "saved release as the current installed version",
        ),
        (
            &["rollback", "--help"][..],
            "retained previous installed version",
        ),
        (&["remove", "--help"][..], "keeping persistent saved data"),
        (
            &["source", "relink", "--help"][..],
            "same registered game files",
        ),
        (
            &["library", "export", "--help"][..],
            "without application files",
        ),
    ] {
        let output = Command::new(cli_binary()).args(args).output().unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        let help = std::str::from_utf8(&output.stdout).unwrap();
        assert!(help.contains(expected), "{args:?}: {help}");
    }
    let relink = Command::new(cli_binary())
        .args(["source", "relink", "--help"])
        .output()
        .unwrap();
    let help = std::str::from_utf8(&relink.stdout).unwrap();
    assert!(help.contains("--apply"));
    assert!(help.contains("--expected-plan"));
    let ensure = Command::new(cli_binary())
        .args(["ensure", "--help"])
        .output()
        .unwrap();
    let help = std::str::from_utf8(&ensure.stdout).unwrap();
    assert!(help.contains("Release channel if needed"));
    assert!(help.contains("an existing install is not moved"));
    let export = Command::new(cli_binary())
        .args(["library", "export", "--help"])
        .output()
        .unwrap();
    let help = std::str::from_utf8(&export.stdout).unwrap();
    assert!(help.contains("Write metadata to PATH instead of printing it"));
}

#[test]
fn installation_and_external_help_explain_review_binding_and_file_ownership() {
    for (args, phrases) in [
        (
            &["installation", "plan", "--help"][..],
            &["without mutation", "Catalog port ID", "managed install"][..],
        ),
        (
            &["installation", "run", "--help"][..],
            &[
                "--expected-plan",
                "Plan SHA-256 returned by `installation plan`",
                "changed inputs refuse the install",
                "--yes",
                "plan check still applies",
            ][..],
        ),
        (
            &["external", "preview", "--help"][..],
            &["already prepared runtime", "no files are copied"][..],
        ),
        (
            &["external", "managed-preview", "--help"][..],
            &[
                "retaining the current external installation",
                "external folder cannot be reused",
            ][..],
        ),
        (
            &["external", "change-to-managed", "--help"][..],
            &[
                "without touching external files",
                "--expected-preview",
                "changed facts refuse",
                "--yes",
                "not adopted",
            ][..],
        ),
        (
            &["external", "register", "--help"][..],
            &[
                "use-in-place runtime registration",
                "Portcove uses it in place",
                "--yes",
                "files are rechecked",
            ][..],
        ),
        (
            &["external", "remove", "--help"][..],
            &[
                "registration should be forgotten",
                "external files stay in place",
            ][..],
        ),
    ] {
        let output = Command::new(cli_binary()).args(args).output().unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        let help = std::str::from_utf8(&output.stdout).unwrap();
        for phrase in phrases {
            assert!(
                help.contains(phrase),
                "{args:?}: missing {phrase:?} in {help}"
            );
        }
    }
}

#[test]
fn library_transfer_help_explains_inputs_review_binding_and_recovery_paths() {
    for (args, phrases) in [
        (
            &["library", "import", "--help"][..],
            &[
                "Metadata JSON written by `library export`; contains no payload bytes",
                "Copied library folder containing the exported content roots",
                "never modified by import",
                "new or empty root",
                "Plan SHA-256 from this import review",
                "changed metadata or payloads refuse the import",
                "--library <new-or-empty-root> --json library import",
            ][..],
        ),
        (
            &["library", "move", "--help"][..],
            &[
                "New directory beneath an existing parent",
                "must not overlap the original library",
                "retain the original as a recovery copy",
                "Plan SHA-256 from this move review",
                "changed inputs refuse the move",
                "--library <original> --json library move",
            ][..],
        ),
        (
            &["library", "resume-import", "--help"][..],
            &["--library <destination>", "input backup remains unchanged"][..],
        ),
        (
            &["library", "abort-import", "--help"][..],
            &[
                "--library <destination>",
                "incomplete destination stays closed",
                "no copied files are deleted",
            ][..],
        ),
        (
            &["library", "resume-move", "--help"][..],
            &["--library <original>", "retained original directory"][..],
        ),
        (
            &["library", "abort-move", "--help"][..],
            &[
                "--library <original>",
                "refuses after authority publication",
                "copied files remain",
            ][..],
        ),
    ] {
        let output = Command::new(cli_binary()).args(args).output().unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        let help = std::str::from_utf8(&output.stdout).unwrap();
        for phrase in phrases {
            assert!(
                help.contains(phrase),
                "{args:?}: missing {phrase:?} in {help}"
            );
        }
    }
}

#[test]
fn first_use_help_identifies_player_and_external_client_routes() {
    let root = Command::new(cli_binary()).arg("--help").output().unwrap();
    assert!(root.status.success());
    let root = std::str::from_utf8(&root.stdout).unwrap();
    for phrase in [
        "catalog list",
        "plan PORT_ID",
        "capabilities",
        "schema export",
        "--library",
        "--jsonl",
        "--non-interactive",
        "Install or stage a selected port release",
    ] {
        assert!(root.contains(phrase), "missing {phrase} in root help");
    }
    for (args, phrase) in [
        (
            &["source", "remove", "--help"][..],
            "without deleting the original files",
        ),
        (
            &["install", "--help"][..],
            "without activating it as the current version",
        ),
        (&["backup", "restore", "--help"][..], "managed saved data"),
    ] {
        let output = Command::new(cli_binary()).args(args).output().unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        let help = std::str::from_utf8(&output.stdout).unwrap();
        assert!(help.contains(phrase), "{args:?}: {help}");
    }
}

#[test]
fn cli_guide_read_only_examples_run_against_an_empty_fixture() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    for args in [
        &["catalog", "list"][..],
        &["catalog", "show", "lighthouse"][..],
        &["source", "list"][..],
        &["status", "lighthouse"][..],
        &["activity"][..],
        &["backup", "list", "lighthouse"][..],
    ] {
        let output = portcove(&library, args);
        assert!(output.status.success(), "{args:?}: {output:?}");
    }
}

#[test]
fn cli_refuses_library_work_while_application_replacement_is_exclusive() {
    let temporary = tempfile::tempdir().unwrap();
    let preferences_path = temporary.path().join("host/preferences.json");
    let runtime_lock = temporary.path().join("host/runtime.lock");
    let replacement =
        portcove_core::ApplicationUpdateExclusivityGuard::acquire(&runtime_lock).unwrap();
    let output = Command::new(cli_binary())
        .env("PORTCOVE_PREFERENCES", &preferences_path)
        .env("PORTCOVE_APPLICATION_RUNTIME_LOCK", &runtime_lock)
        .arg("--library")
        .arg(temporary.path().join("alternate-library"))
        .args(["--json", "status", "lighthouse"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(14));
    let response = json_stdout(&output);
    assert_eq!(response["error"]["code"], "conflict");
    assert!(
        response["error"]["message"]
            .as_str()
            .unwrap()
            .contains("application update replacement")
    );
    assert!(!temporary.path().join("alternate-library").exists());
    drop(replacement);
}

#[test]
fn json_and_jsonl_preserve_machine_error_fields_and_share_core_presentation() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let plain = portcove(
        &library,
        &[
            "--json",
            "--non-interactive",
            "channel",
            "set",
            "ghostship",
            "beta",
        ],
    );
    let stream = portcove(
        &library,
        &[
            "--jsonl",
            "--non-interactive",
            "channel",
            "set",
            "ghostship",
            "beta",
        ],
    );
    assert_eq!(plain.status.code(), Some(3));
    assert_eq!(stream.status.code(), Some(3));
    let plain = json_stdout(&plain);
    let stream: Value = serde_json::from_str(
        String::from_utf8_lossy(&stream.stdout)
            .lines()
            .last()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(plain["schema_version"], portcove_core::API_SCHEMA_VERSION);
    assert_eq!(stream["schema_version"], portcove_core::API_SCHEMA_VERSION);
    assert_eq!(plain["error"], stream["error"]);
    assert_eq!(plain["error"]["code"], "unsupported");
    assert!(
        plain["error"]["message"]
            .as_str()
            .unwrap()
            .contains("does not offer")
    );
    assert_eq!(plain["error"]["details"], serde_json::json!({}));
    assert_eq!(plain["error"]["presentation"]["mutation_state"], "unknown");
    assert_eq!(
        plain["error"]["presentation"]["presentation_key"],
        "operation_unsupported"
    );
}

#[test]
fn human_failures_keep_paths_and_credentials_out_of_primary_copy() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let private_id = "fixture-token=owned-private";
    let plain = portcove(&library, &["catalog", "show", private_id]);
    assert_eq!(plain.status.code(), Some(4));
    let plain = String::from_utf8(plain.stderr).unwrap();
    assert!(plain.contains("A required item is no longer available."));
    assert!(!plain.contains(private_id));
    assert!(!plain.contains("No files were changed"));
    let technical = portcove(
        &library,
        &["--technical-details", "catalog", "show", private_id],
    );
    assert_eq!(technical.status.code(), Some(4));
    let technical = String::from_utf8(technical.stderr).unwrap();
    assert!(technical.contains("Technical details (redacted):"));
    assert!(technical.contains("[REDACTED]"));
    assert!(!technical.contains("owned-private"));
}

#[test]
fn activity_history_plain_output_keeps_failure_details_private() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let private_id = "fixture-token=owned-private";
    let failed = portcove(&library, &["--json", "verify", private_id]);
    assert!(!failed.status.success());
    let before = json_stdout(&portcove(&library, &["--json", "activity"]));
    let record = &before["data"]["records"][0];
    assert_eq!(record["target_id"], private_id);
    assert_eq!(record["status"], "failed");
    assert!(record["failure"].is_object());
    let id = record["id"].as_str().unwrap();
    let plain = portcove(&library, &["activity"]);
    let plain = human_stdout(&plain);
    assert!(plain.contains(id));
    assert!(
        plain.contains(
            record["failure"]["presentation"]["summary"]
                .as_str()
                .unwrap()
        )
    );
    assert!(!plain.contains("owned-private"));
    assert!(!plain.contains("No files were changed"));
}

#[test]
fn activity_history_technical_output_keeps_failure_details_redacted() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let private_id = "fixture-token=owned-private";
    let failed = portcove(&library, &["--json", "verify", private_id]);
    assert!(!failed.status.success());
    let technical = portcove(&library, &["--technical-details", "activity"]);
    let technical = human_stdout(&technical);
    assert!(technical.contains("Technical details (redacted):"));
    assert!(technical.contains("[REDACTED]"));
    assert!(!technical.contains("owned-private"));
}

#[test]
fn activity_history_keeps_machine_records_unchanged_across_formats() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let private_id = "fixture-token=owned-private";
    let failed = portcove(&library, &["--json", "verify", private_id]);
    assert!(!failed.status.success());
    let before = json_stdout(&portcove(&library, &["--json", "activity"]));
    let id = before["data"]["records"][0]["id"].as_str().unwrap();
    let after = json_stdout(&portcove(
        &library,
        &["--technical-details", "--json", "activity"],
    ));
    assert_eq!(before["data"], after["data"]);
    let stream = portcove(&library, &["--technical-details", "--jsonl", "activity"]);
    assert!(stream.status.success());
    let result: Value = serde_json::from_str(
        String::from_utf8_lossy(&stream.stdout)
            .lines()
            .last()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(before["data"], result["data"]);
    let logs = json_stdout(&portcove(&library, &["--json", "activity", "log", id]));
    assert_eq!(logs["data"], serde_json::json!([]));
}

#[test]
fn preparation_plan_reports_missing_inputs_without_starting_work() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    for (port, code, exit) in [
        ("opengoal-jak1", "not_found", 4),
        ("zelda64-recomp", "unsupported", 3),
    ] {
        let output = portcove(
            &library,
            &["--json", "--non-interactive", "preparation", "plan", port],
        );
        assert_eq!(output.status.code(), Some(exit));
        let response = json_stdout(&output);
        assert_eq!(response["command"], "preparation.plan");
        assert_eq!(response["error"]["code"], code);
    }
    let activities = json_stdout(&portcove(&library, &["--json", "activity"]));
    assert!(activities["data"]["records"].as_array().unwrap().is_empty());
    assert_eq!(activities["data"]["active_and_actionable_complete"], true);
    assert_eq!(activities["data"]["terminal_history_complete"], true);
    let schema = json_stdout(&portcove(
        &library,
        &["--json", "schema", "export", "--contract", "output"],
    ));
    assert!(schema["data"]["preparation_plan"]["properties"]["inputs"].is_object());
    assert_eq!(
        schema["data"]["preparation_options"]["additionalProperties"],
        false
    );
}

#[test]
fn successor_preparation_declares_its_command_and_schema() {
    let directory = tempfile::tempdir().unwrap();
    let missing = directory.path().join("unopened");
    let caps = json_stdout(&portcove(&missing, &["--json", "capabilities"]));
    assert!(
        caps["data"]["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|name| name == "catalog.prepare-successor-evidence")
    );
    let schema = json_stdout(&portcove(
        &missing,
        &["--json", "schema", "export", "--contract", "output"],
    ));
    let preparation = &schema["data"]["successor_evidence_preparation"];
    for field in [
        "predecessor",
        "successor",
        "anchor_observations",
        "selected_at",
    ] {
        assert!(preparation["properties"][field].is_object(), "{field}");
    }
    let help = portcove(
        &missing,
        &["catalog", "prepare-successor-evidence", "--help"],
    );
    assert!(help.status.success());
    assert!(
        String::from_utf8(help.stdout)
            .unwrap()
            .contains("--predecessor-library")
    );
    assert!(!missing.exists());
}

#[test]
fn successor_preparation_refuses_unknown_subject_and_preserves_both_libraries() {
    let directory = tempfile::tempdir().unwrap();
    let current = directory.path().join("current");
    let previous = directory.path().join("previous");
    for library in [&current, &previous] {
        assert!(
            portcove(library, &["--json", "library", "identity"])
                .status
                .success()
        );
    }
    let before =
        [&current, &previous].map(|path| std::fs::read(path.join("portcove.sqlite3")).unwrap());
    let output = portcove(
        &current,
        &[
            "--json",
            "catalog",
            "prepare-successor-evidence",
            "unknown-successor-fixture",
            "--predecessor-library",
            previous.to_str().unwrap(),
        ],
    );
    assert!(!output.status.success());
    let response = json_stdout(&output);
    assert_eq!(response["command"], "catalog.prepare-successor-evidence");
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "not_found");
    let after =
        [&current, &previous].map(|path| std::fs::read(path.join("portcove.sqlite3")).unwrap());
    assert_eq!(before, after);
}

#[test]
fn schema_contract_direction_is_explicit_compatible_and_library_free() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("unopened");
    let implicit = json_stdout(&portcove(&library, &["--json", "schema", "export"]));
    let input = json_stdout(&portcove(
        &library,
        &["--json", "schema", "export", "--contract", "input"],
    ));
    assert_eq!(implicit, input);
    let output = json_stdout(&portcove(
        &library,
        &["--json", "schema", "export", "--contract", "output"],
    ));
    assert_eq!(output["command"], "schema.export");
    assert_eq!(
        input["data"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        output["data"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>()
    );
    let input_install = &input["data"]["status"]["$defs"]["InstallRecord"];
    let output_install = &output["data"]["status"]["$defs"]["InstallRecord"];
    for field in ["artifact", "manifest_sha256", "selected_executable"] {
        assert!(
            !input_install["required"]
                .as_array()
                .unwrap()
                .contains(&Value::String(field.into()))
        );
        assert!(
            output_install["required"]
                .as_array()
                .unwrap()
                .contains(&Value::String(field.into()))
        );
    }
    let invalid = portcove(
        &library,
        &["--json", "schema", "export", "--contract", "unknown"],
    );
    assert_eq!(invalid.status.code(), Some(2));
    assert_eq!(json_stdout(&invalid)["error"]["code"], "usage");
    assert!(!library.exists());
}

#[test]
fn upstream_observation_is_offline_and_does_not_open_a_library() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("unopened");
    let observation = temporary.path().join("observation.json");
    std::fs::write(
        &observation,
        include_str!("fixtures/upstream-observation.json"),
    )
    .unwrap();
    let arguments = [
        "--json",
        "catalog",
        "inspect-observation",
        "shipwright",
        observation.to_str().unwrap(),
        "--repository-id",
        "472575717",
    ];
    let output = portcove(&library, &arguments);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let response = json_stdout(&output);
    assert_eq!(response["command"], "catalog.inspect-observation");
    assert_eq!(
        response["data"]["facts_sha256"],
        "cdbe83850467e64c075dc5c4f91089c7844c5375d21e14236b79adb8e0c571ca"
    );
    assert_eq!(
        response["data"]["evidence"]["catalog_admission_assessed"],
        false
    );
    assert!(
        response["data"]["projections"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["latest_eligible"].is_null())
    );
    assert!(!library.exists());
    std::fs::write(&observation, "{}").unwrap();
    let rejected = portcove(&library, &arguments);
    assert!(!rejected.status.success());
    assert_eq!(
        json_stdout(&rejected)["command"],
        "catalog.inspect-observation"
    );
    assert!(!library.exists());
    let missing_identity = portcove(&library, &arguments[..5]);
    assert_eq!(missing_identity.status.code(), Some(2));
    assert_eq!(json_stdout(&missing_identity)["error"]["code"], "usage");
    assert!(!library.exists());
}

#[test]
fn provider_upstream_observation_uses_explicit_mode_without_opening_library() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("unopened");
    let observation = temporary.path().join("provider-observation.json");
    std::fs::write(
        &observation,
        include_str!("fixtures/provider-direct-observation.json"),
    )
    .unwrap();
    let arguments = [
        "--json",
        "catalog",
        "inspect-observation",
        "openpete",
        observation.to_str().unwrap(),
        "--provider-facts",
    ];
    let output = portcove(&library, &arguments);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let response = json_stdout(&output);
    assert_eq!(response["data"]["format"], 2);
    assert_eq!(
        response["data"]["provider_identity"]["provider"],
        "direct-manifest"
    );
    assert_eq!(
        response["data"]["evidence"]["artifact_bytes_verified"],
        false
    );
    assert!(!library.exists());
    let conflicting = portcove(
        &library,
        &[
            "--json",
            "catalog",
            "inspect-observation",
            "openpete",
            observation.to_str().unwrap(),
            "--provider-facts",
            "--repository-id",
            "1",
        ],
    );
    assert_eq!(conflicting.status.code(), Some(2));
    assert!(!library.exists());
}

#[test]
fn exported_source_assessment_separates_facts_without_opening_library() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("unopened");
    let output = portcove(&library, &["--json", "schema", "export"]);
    assert!(output.status.success());
    let response = json_stdout(&output);
    assert_eq!(
        response["schema_version"],
        portcove_core::API_SCHEMA_VERSION
    );
    let schema = &response["data"]["source_assessment"];
    for field in [
        "health",
        "classification",
        "contract",
        "admission",
        "evidence",
    ] {
        assert!(schema["properties"][field].is_object(), "{field}");
    }
    assert!(
        schema["$defs"]["SourceHealth"]["enum"]
            .as_array()
            .unwrap()
            .contains(&Value::String("not_baselined".into()))
    );
    assert!(!library.exists());
    let inspection = &response["data"]["source_inspection"];
    for field in [
        "schema_version",
        "profile_id",
        "health",
        "state_code",
        "summary",
        "next_action",
        "registered",
        "inspection",
        "problem",
        "expected_identity",
        "applications",
        "evidence",
        "legacy",
    ] {
        assert!(inspection["properties"][field].is_object(), "{field}");
    }
    assert!(
        inspection["$defs"]["SourceValidatorResult"]["enum"]
            .as_array()
            .unwrap()
            .contains(&Value::String("not_run".into()))
    );
    assert_eq!(
        inspection["$defs"]["SourceComponentKind"]["enum"],
        serde_json::json!(["file_set_member", "optical_disc"])
    );
    let selection = &response["data"]["library_selection"];
    assert!(selection["properties"]["root"].is_object());
    assert_eq!(
        selection["$defs"]["LibrarySelectionSource"]["enum"],
        serde_json::json!(["invocation", "saved", "platform_default"])
    );
    let catalog = &response["data"]["source_catalog"];
    for field in ["evidence", "identities", "contracts", "validators"] {
        assert!(catalog["properties"][field].is_object(), "{field}");
    }
    assert!(
        catalog["$defs"]["DigestScope"]["enum"]
            .as_array()
            .unwrap()
            .contains(&Value::String("canonical-n64-big-endian".into()))
    );
    assert!(response["data"]["catalog"]["properties"]["source_catalog"].is_object());
    let output = &response["data"]["output_destination_preview"];
    for field in [
        "current",
        "proposed",
        "availability",
        "ownership",
        "affected_installs",
        "moves_existing_install",
        "preview_sha256",
    ] {
        assert!(output["properties"][field].is_object(), "{field}");
    }
    assert_eq!(
        output["$defs"]["OutputDestinationAvailability"]["enum"],
        serde_json::json!(["available", "full", "unavailable"])
    );
    assert_eq!(
        output["$defs"]["OutputDestinationOwnership"]["enum"],
        serde_json::json!([
            "library_default",
            "unclaimed",
            "owned_by_port",
            "owned_by_another_port",
            "unrelated_content",
            "invalid",
            "unknown"
        ])
    );
    let relocation = &response["data"]["output_relocation_plan"];
    for field in [
        "current",
        "destination_root",
        "installs",
        "required_bytes",
        "sources_will_move",
        "user_data_will_move",
        "backups_will_move",
        "plan_sha256",
    ] {
        assert!(relocation["properties"][field].is_object(), "{field}");
    }
}

#[test]
fn catalog_trust_commands_require_review_and_preserve_embedded_offline_use() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let original = json_stdout(&portcove(&library, &["--json", "catalog", "status"]));
    assert_eq!(original["data"]["provenance"]["origin"], "embedded");
    assert_eq!(original["data"]["highest_sequence"], 0);
    // RFC 8032 test-vector public key, never a production signing identity.
    let public_key = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
    let no_consent = portcove(
        &library,
        &[
            "--json",
            "--non-interactive",
            "catalog",
            "trust-key",
            public_key,
        ],
    );
    assert!(!no_consent.status.success());
    let trust = portcove(
        &library,
        &["--json", "catalog", "trust-key", public_key, "--yes"],
    );
    assert!(trust.status.success());
    let data = json_stdout(&trust)["data"].clone();
    assert_eq!(data["provenance"]["origin"], "embedded");
    assert_eq!(data["trusted_keys"][0]["public_key"], public_key);
    let id = data["trusted_keys"][0]["key_id"].as_str().unwrap();
    let stale = portcove(
        &library,
        &[
            "--json",
            "catalog",
            "revoke-key",
            id,
            "--expected-state",
            original["data"]["state_sha256"].as_str().unwrap(),
        ],
    );
    assert_eq!(json_stdout(&stale)["error"]["code"], "conflict");
    let revoke = portcove(
        &library,
        &[
            "--json",
            "catalog",
            "revoke-key",
            id,
            "--expected-state",
            data["state_sha256"].as_str().unwrap(),
        ],
    );
    assert!(revoke.status.success());
    assert_eq!(
        json_stdout(&revoke)["data"]["trusted_keys"],
        serde_json::json!([])
    );
    let doctor = json_stdout(&portcove(&library, &["--json", "doctor"]));
    assert_eq!(doctor["data"]["catalog_provenance"]["origin"], "embedded");
}
#[test]
fn cancellation_from_another_cli_stops_discovery_with_a_durable_cancelled_result() {
    let temporary = tempfile::tempdir().unwrap();
    let sources = temporary.path().join("sources");
    std::fs::create_dir(&sources).unwrap();
    let source = sources.join("synthetic.z64");
    let original = b"synthetic source";
    std::fs::write(&source, original).unwrap();
    let library = temporary.path().join("library");
    let service =
        portcove_core::PortcoveService::new(portcove_core::Library::open(&library).unwrap())
            .unwrap();
    let request = portcove_core::SourceDiscoveryRequest {
        roots: vec![sources],
        profile_ids: vec!["mario-kart-64".into()],
        limits: portcove_core::SourceDiscoveryLimits::default(),
    };
    let mut events = Vec::new();

    // Discovery registers its cancellable activity before emitting Started.
    // Hold the worker here until the real CLI writes its request from another process.
    let result = service.discover_sources_with_progress(&request, |event| {
        let event = serde_json::to_value(event).unwrap();
        if event["type"] == "started" {
            assert_eq!(event["schema_version"], 3);
            let id = event["operation_id"].as_str().unwrap();
            let cancelled = portcove(&library, &["--json", "cancel", id]);
            assert!(cancelled.status.success(), "{cancelled:?}");
            assert_eq!(json_stdout(&cancelled)["data"]["requested"], true);
        }
        events.push(event);
    });

    assert_eq!(
        result.unwrap_err().code,
        portcove_core::ErrorCode::Cancelled
    );
    let started = events.first().unwrap();
    assert_eq!(started["type"], "started");
    let id = started["operation_id"].as_str().unwrap();
    let finished = events.last().unwrap();
    assert_eq!(finished["operation_id"], id);
    assert_eq!(finished["type"], "finished");
    assert_eq!(finished["result"], "cancelled");
    let ledger = json_stdout(&portcove(&library, &["--json", "activity"]));
    assert_eq!(ledger["data"]["records"][0]["id"], id);
    assert_eq!(ledger["data"]["records"][0]["status"], "cancelled");
    assert_eq!(
        json_stdout(&portcove(&library, &["--json", "source", "list"]))["data"],
        serde_json::json!([])
    );
    assert_eq!(std::fs::read(source).unwrap(), original);
}

fn portcove(library: &std::path::Path, args: &[&str]) -> Output {
    Command::new(cli_binary())
        .arg("--library")
        .arg(library)
        .args(args)
        .output()
        .expect("Portcove CLI should start")
}

/// The CLI with one extra environment variable, such as a qualification root.
#[cfg(feature = "qualification-fixtures")]
fn portcove_with(
    library: &std::path::Path,
    variable: (&str, &std::path::Path),
    args: &[&str],
) -> Output {
    Command::new(cli_binary())
        .env(variable.0, variable.1)
        .arg("--library")
        .arg(library)
        .args(args)
        .output()
        .expect("Portcove CLI should start")
}

fn portcove_preferences(preferences: &std::path::Path, args: &[&str]) -> Output {
    Command::new(cli_binary())
        .env("PORTCOVE_PREFERENCES", preferences)
        .args(args)
        .output()
        .expect("Portcove CLI should start")
}

fn portcove_tool(
    preferences: &std::path::Path,
    library: &std::path::Path,
    args: &[&str],
) -> Output {
    Command::new(cli_binary())
        .env("PORTCOVE_PREFERENCES", preferences)
        .env_remove("PORTCOVE_CHDMAN")
        .env_remove("PORTCOVE_DOLPHIN_TOOL")
        .arg("--library")
        .arg(library)
        .args(args)
        .output()
        .expect("Portcove CLI should start")
}

fn compile_native_fixture(directory: &std::path::Path) -> std::path::PathBuf {
    if let Some(prepared) = std::env::var_os("PORTCOVE_HOST_TOOL_FIXTURE") {
        let executable = directory.join(if cfg!(windows) {
            "chdman-fixture.exe"
        } else {
            "chdman-fixture"
        });
        std::fs::copy(prepared, &executable).unwrap();
        return executable;
    }
    let source = directory.join("chdman_fixture.rs");
    std::fs::write(
        &source,
        include_str!("../../portcove-core/src/testdata/host_tool_probe.rs.txt"),
    )
    .unwrap();
    let executable = directory.join(if cfg!(windows) {
        "chdman-fixture.exe"
    } else {
        "chdman-fixture"
    });
    let compiled = Command::new("rustc")
        .arg("--edition=2024")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "fixture compilation failed: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    executable
}

#[test]
fn disc_tool_commands_are_library_free_restart_safe_and_machine_readable() {
    let temporary = tempfile::tempdir().unwrap();
    let preferences = temporary.path().join("config/preferences.json");
    let library = temporary.path().join("must-not-be-opened");
    let helper = compile_native_fixture(temporary.path());
    let helper_text = helper.to_str().unwrap();

    let listed = portcove_tool(&preferences, &library, &["--json", "tool", "list"]);
    assert!(listed.status.success());
    let listed = json_stdout(&listed);
    assert_eq!(listed["command"], "tool.list");
    assert_eq!(listed["data"].as_array().unwrap().len(), 2);
    assert_eq!(
        listed["data"][0]["official_url"],
        "https://www.mamedev.org/release.html"
    );
    assert!(!library.exists());
    assert!(!preferences.exists());

    let configured = json_stdout(&portcove_tool(
        &preferences,
        &library,
        &["--json", "tool", "set-path", "chdman", helper_text],
    ));
    assert_eq!(configured["command"], "tool.set-path");
    assert_eq!(configured["data"]["state"], "success");
    assert_eq!(configured["data"]["persisted"], true);
    assert!(configured["data"]["sha256"].as_str().is_some());
    assert!(!library.exists());

    let restarted = json_stdout(&portcove_tool(
        &preferences,
        &library,
        &["--json", "tool", "list"],
    ));
    let chdman = restarted["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["id"] == "chdman")
        .unwrap();
    assert_eq!(chdman["state"], "available");
    assert_eq!(chdman["source"], "saved");
    assert_eq!(chdman["path"], helper_text);

    let missing = temporary.path().join("missing-chdman");
    let rejected = json_stdout(&portcove_tool(
        &preferences,
        &library,
        &[
            "--json",
            "tool",
            "set-path",
            "chdman",
            missing.to_str().unwrap(),
        ],
    ));
    assert_eq!(rejected["data"]["state"], "missing");
    assert_eq!(rejected["data"]["persisted"], false);
    let preserved = json_stdout(&portcove_tool(
        &preferences,
        &library,
        &["--json", "tool", "list"],
    ));
    let chdman = preserved["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["id"] == "chdman")
        .unwrap();
    assert_eq!(chdman["path"], helper_text);
    assert_eq!(chdman["source"], "saved");

    let cleared = json_stdout(&portcove_tool(
        &preferences,
        &library,
        &["--jsonl", "tool", "clear-path", "chdman"],
    ));
    assert_eq!(cleared["type"], "result");
    assert_eq!(cleared["command"], "tool.clear-path");
    assert_ne!(cleared["data"]["source"], "saved");

    let unknown = portcove_tool(
        &preferences,
        &library,
        &["--json", "tool", "clear-path", "https://example.com"],
    );
    assert_eq!(unknown.status.code(), Some(2));
    assert_eq!(json_stdout(&unknown)["error"]["code"], "usage");

    let human = portcove_tool(&preferences, &library, &["tool", "list"]);
    let human = String::from_utf8(human.stdout).unwrap();
    assert!(human.contains("Disc tools (2)"));
    assert!(human.contains("OFFICIAL SITE"));
    assert!(!library.exists());
}

#[test]
fn dat_commands_save_list_and_forget_references_without_a_library() {
    let temporary = tempfile::tempdir().unwrap();
    let preferences = temporary.path().join("preferences.json");
    let library = temporary.path().join("library");
    let dat = temporary.path().join("Example - Console.dat");
    std::fs::write(
        &dat,
        format!(
            "<?xml version=\"1.0\"?><datafile><header><name>Example - Console</name></header><game name=\"Example (Europe)\"><rom name=\"Example (Europe).bin\" size=\"4\" sha1=\"{}\"/></game></datafile>",
            "1".repeat(40)
        ),
    )
    .unwrap();

    let added = json_stdout(&portcove_tool(
        &preferences,
        &library,
        &["--json", "dat", "add", dat.to_str().unwrap()],
    ));
    assert_eq!(added["data"]["name"], "Example - Console");
    assert_eq!(added["data"]["state"], "ready");
    let id = added["data"]["id"].as_str().unwrap().to_owned();

    let listed = json_stdout(&portcove_tool(
        &preferences,
        &library,
        &["--jsonl", "dat", "list"],
    ));
    assert_eq!(listed["command"], "dat.list");
    assert_eq!(listed["data"][0]["id"], id);

    let invalid = temporary.path().join("invalid.dat");
    std::fs::write(&invalid, "<datafile>").unwrap();
    let refused = portcove_tool(
        &preferences,
        &library,
        &["--json", "dat", "add", invalid.to_str().unwrap()],
    );
    assert_ne!(refused.status.code(), Some(0));

    let human = portcove_tool(&preferences, &library, &["dat", "list"]);
    let human = String::from_utf8(human.stdout).unwrap();
    assert!(human.contains("DAT files (1)"), "{human}");
    assert!(human.contains("They don’t change which files a game accepts."));

    let removed = json_stdout(&portcove_tool(
        &preferences,
        &library,
        &["--json", "dat", "remove", &id],
    ));
    assert_eq!(removed["data"].as_array().unwrap().len(), 0);
    assert!(dat.exists(), "removing a reference leaves the DAT file");
    assert!(!library.exists());
}

#[test]
fn library_preference_commands_are_library_free_recoverable_and_shared_with_startup() {
    let temporary = tempfile::tempdir().unwrap();
    let preferences = temporary.path().join("config/preferences.json");
    let selected = temporary.path().join("selected");
    std::fs::create_dir(&selected).unwrap();

    let initial = json_stdout(&portcove_preferences(
        &preferences,
        &["--json", "library", "show"],
    ));
    assert_eq!(initial["data"]["source"], "platform_default");
    assert!(!preferences.exists());

    let saved = json_stdout(&portcove_preferences(
        &preferences,
        &["--json", "library", "set", selected.to_str().unwrap()],
    ));
    assert_eq!(saved["data"]["source"], "saved");
    assert_eq!(
        saved["data"]["root"],
        std::fs::canonicalize(&selected).unwrap().to_str().unwrap()
    );
    assert_eq!(std::fs::read_dir(&selected).unwrap().count(), 0);

    let storage = json_stdout(&portcove_preferences(&preferences, &["--json", "storage"]));
    assert_eq!(storage["data"]["library_root"], saved["data"]["root"]);

    std::fs::write(&preferences, b"{").unwrap();
    let damaged = portcove_preferences(&preferences, &["--json", "library", "show"]);
    assert!(!damaged.status.success());
    assert_eq!(json_stdout(&damaged)["error"]["code"], "state");
    let reset = json_stdout(&portcove_preferences(
        &preferences,
        &["--json", "library", "reset"],
    ));
    assert_eq!(reset["data"]["source"], "platform_default");
    assert!(selected.join("portcove.sqlite3").is_file());
}

#[test]
fn declining_backup_deletion_is_a_neutral_non_mutating_result() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let user = library.join("user/zelda64-recomp");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(user.join("save.dat"), b"preserve").unwrap();
    let created = json_stdout(&portcove(
        &library,
        &["--json", "backup", "create", "zelda64-recomp"],
    ));
    let backup_id = created["data"]["id"].as_str().unwrap();
    let declined = decline_backup_action(
        &library,
        &["backup", "delete", "zelda64-recomp", backup_id],
        Some("Delete backup review\n"),
    );

    assert!(declined.status.success());
    let text = std::str::from_utf8(&declined.stdout).unwrap();
    assert!(text.contains("Backup deletion cancelled. No changes were made."));
    assert!(text.contains("Preserved: live managed saved data and other backups."));
    assert!(text.contains(&format!("Backup: {backup_id}")));
    assert!(text.contains(&format!(
        "Backup SHA-256: {}",
        created["data"]["sha256"].as_str().unwrap(),
    )));
    assert_eq!(std::fs::read(user.join("save.dat")).unwrap(), b"preserve");
    let listed = json_stdout(&portcove(
        &library,
        &["--json", "backup", "list", "zelda64-recomp"],
    ));
    assert_eq!(listed["data"]["state"], "healthy");
    assert_eq!(listed["data"]["backups"][0]["id"], backup_id);
}

fn decline_backup_action(
    library: &std::path::Path,
    args: &[&str],
    heading: Option<&str>,
) -> Output {
    let mut child = Command::new(cli_binary())
        .arg("--library")
        .arg(library)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut prefix = heading.map_or_else(Vec::new, |text| vec![0; text.len()]);
    if let Some(heading) = heading {
        // The real child must display its review before it receives consent.
        child
            .stdout
            .as_mut()
            .unwrap()
            .read_exact(&mut prefix)
            .unwrap();
        assert_eq!(prefix, heading.as_bytes());
    }
    child.stdin.as_mut().unwrap().write_all(b"n\n").unwrap();
    let mut output = child.wait_with_output().unwrap();
    prefix.extend_from_slice(&output.stdout);
    output.stdout = prefix;
    output
}

#[test]
fn backup_restore_review_and_decline_preserve_current_data_and_the_selected_backup() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let user = library.join("user/zelda64-recomp");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(user.join("save.dat"), b"backup contents").unwrap();
    let created = json_stdout(&portcove(
        &library,
        &["--json", "backup", "create", "zelda64-recomp"],
    ));
    let backup_id = created["data"]["id"].as_str().unwrap();
    std::fs::write(user.join("save.dat"), b"current contents").unwrap();
    let declined = decline_backup_action(
        &library,
        &["backup", "restore", "zelda64-recomp", backup_id],
        Some("Restore backup review\n"),
    );
    assert!(declined.status.success());
    let text = std::str::from_utf8(&declined.stdout).unwrap();
    assert!(text.contains("Current managed saved data exists: yes"));
    assert!(text.contains("create a safety backup of current managed saved data"));
    assert!(text.contains("Backup restore cancelled. No changes were made."));
    assert_eq!(
        std::fs::read(user.join("save.dat")).unwrap(),
        b"current contents"
    );
    let listed = json_stdout(&portcove(
        &library,
        &["--json", "backup", "list", "zelda64-recomp"],
    ));
    assert_eq!(listed["data"]["backups"].as_array().unwrap().len(), 1);
    assert_eq!(listed["data"]["backups"][0], created["data"]);

    std::fs::remove_file(user.join("save.dat")).unwrap();
    let restored = portcove(
        &library,
        &["backup", "restore", "zelda64-recomp", backup_id, "--yes"],
    );
    assert!(restored.status.success());
    let text = human_stdout(&restored);
    assert!(text.contains("Current managed saved data exists: yes"));
    assert!(text.contains("no safety backup is planned"));
    assert!(!text.contains("create a safety backup"));
    assert_eq!(
        std::fs::read(user.join("save.dat")).unwrap(),
        b"backup contents"
    );
}

#[test]
fn machine_backup_cancellation_keeps_its_existing_result_without_human_review() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let user = library.join("user/zelda64-recomp");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(user.join("save.dat"), b"preserve").unwrap();
    let created = json_stdout(&portcove(
        &library,
        &["--json", "backup", "create", "zelda64-recomp"],
    ));
    let backup_id = created["data"]["id"].as_str().unwrap();
    for mode in ["--json", "--jsonl"] {
        for action in ["delete", "restore"] {
            let output = decline_backup_action(
                &library,
                &[mode, "backup", action, "zelda64-recomp", backup_id],
                None,
            );
            assert!(output.status.success());
            let result = json_stdout(&output);
            assert_eq!(result["command"], format!("backup.{action}"));
            assert_eq!(result["ok"], true);
            assert_eq!(
                result["data"],
                serde_json::json!({"cancelled": true, "changed": false})
            );
            assert!(!String::from_utf8_lossy(&output.stdout).contains("backup review"));
        }
    }
    assert_eq!(std::fs::read(user.join("save.dat")).unwrap(), b"preserve");
}

fn json_stdout(output: &Output) -> Value {
    let stdout = std::str::from_utf8(&output.stdout).expect("stdout should be UTF-8");
    assert_eq!(stdout.lines().count(), 1, "machine stdout: {stdout:?}");
    serde_json::from_str(stdout).expect("stdout should contain one JSON document")
}

fn human_stdout(output: &Output) -> &str {
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    std::str::from_utf8(&output.stdout).expect("stdout should be UTF-8")
}

#[test]
fn library_identity_is_stable_across_processes_and_distinct_from_selection() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("first library");
    let selected = portcove(&library, &["--json", "library", "show"]);
    assert!(selected.status.success());
    assert!(
        !library.exists(),
        "selection inspection must remain library-free"
    );
    let first = json_stdout(&portcove(&library, &["--json", "library", "identity"]));
    assert_eq!(first["command"], "library.identity");
    assert_eq!(
        first["data"]["root"],
        std::fs::canonicalize(&library).unwrap().to_str().unwrap()
    );
    assert!(
        first["data"]["id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
    assert_eq!(
        first,
        json_stdout(&portcove(&library, &["--json", "library", "identity"]))
    );
    let stream = json_stdout(&portcove(&library, &["--jsonl", "library", "identity"]));
    assert_eq!(stream["type"], "result");
    assert_eq!(stream["data"], first["data"]);
    let other = json_stdout(&portcove(
        &temporary.path().join("other"),
        &["--json", "library", "identity"],
    ));
    assert_ne!(first["data"]["id"], other["data"]["id"]);
    let schema = json_stdout(&portcove(
        &library,
        &["--json", "schema", "export", "--contract", "output"],
    ));
    assert_eq!(
        schema["data"]["library_identity"]["required"],
        serde_json::json!(["id", "root"])
    );
}

#[test]
fn library_move_requires_review_and_redirects_later_cli_processes() {
    let temporary = tempfile::tempdir().unwrap();
    let source = temporary.path().join("source");
    let destination = temporary.path().join("destination");
    let identity = json_stdout(&portcove(&source, &["--json", "library", "identity"]));
    let reviewed = portcove(
        &source,
        &["--json", "library", "move", destination.to_str().unwrap()],
    );
    assert!(reviewed.status.success());
    let plan = json_stdout(&reviewed);
    let digest = plan["data"]["plan_sha256"].as_str().unwrap();
    assert!(!destination.exists());
    let missing = portcove(
        &source,
        &[
            "--json",
            "library",
            "move",
            destination.to_str().unwrap(),
            "--apply",
        ],
    );
    assert_eq!(missing.status.code(), Some(2));
    let moved = portcove(
        &source,
        &[
            "--json",
            "library",
            "move",
            destination.to_str().unwrap(),
            "--apply",
            "--expected-plan",
            digest,
        ],
    );
    assert!(moved.status.success(), "{moved:?}");
    assert_eq!(json_stdout(&moved)["data"]["completed"], true);
    for root in [&source, &destination] {
        let observed = json_stdout(&portcove(root, &["--json", "library", "identity"]));
        assert_eq!(observed["data"]["id"], identity["data"]["id"]);
        assert_eq!(
            std::fs::canonicalize(observed["data"]["root"].as_str().unwrap()).unwrap(),
            std::fs::canonicalize(&destination).unwrap()
        );
    }
    let exported = portcove(&source, &["--json", "library", "export"]);
    assert!(exported.status.success());
    assert_eq!(
        json_stdout(&exported)["data"]["original_root"],
        std::fs::canonicalize(destination)
            .unwrap()
            .to_str()
            .unwrap()
    );
    let resumed = portcove(&source, &["--json", "library", "resume-move"]);
    assert!(resumed.status.success());
    assert_eq!(json_stdout(&resumed)["command"], "library.resume_move");
}

#[test]
fn human_library_move_review_and_completion_keep_machine_identity() {
    let temporary = tempfile::tempdir().unwrap();
    let source = temporary.path().join("original library");
    let destination = temporary.path().join("new library");
    let identity = json_stdout(&portcove(&source, &["--json", "library", "identity"]));
    let args = ["library", "move", destination.to_str().unwrap()];
    let plan = json_stdout(&portcove(&source, &["--json", args[0], args[1], args[2]]));
    let preview = portcove(&source, &args);
    let text = human_stdout(&preview);
    assert!(text.starts_with("Library move review\n"));
    assert!(text.contains(&format!(
        "Original library: {}",
        plan["data"]["source_root"].as_str().unwrap()
    )));
    assert!(text.contains(&format!(
        "New destination: {}",
        plan["data"]["destination_root"].as_str().unwrap()
    )));
    assert!(text.contains("Content to copy:"));
    assert!(text.contains("Working space required:"));
    assert!(text.contains("Original retained as a recovery copy: Yes"));
    assert!(text.contains("Review only; no move has been applied."));
    assert!(text.contains("Original game-file references stay at their existing paths."));
    assert!(!text.contains("Schema version:"));
    assert!(!destination.exists());
    let digest = plan["data"]["plan_sha256"].as_str().unwrap();
    assert_eq!(digest.len(), 64);
    assert!(text.contains(&format!("Review SHA-256: {digest}")));
    let stream = json_stdout(&portcove(&source, &["--jsonl", args[0], args[1], args[2]]));
    assert_eq!(stream["type"], "result");
    assert_eq!(stream["data"]["plan_sha256"], digest);
    let stale = portcove(
        &source,
        &[
            args[0],
            args[1],
            args[2],
            "--apply",
            "--expected-plan",
            &"0".repeat(64),
        ],
    );
    assert_eq!(stale.status.code(), Some(14));
    assert!(!destination.exists());
    let moved = portcove(
        &source,
        &[
            args[0],
            args[1],
            args[2],
            "--apply",
            "--expected-plan",
            digest,
        ],
    );
    let text = human_stdout(&moved);
    assert!(text.starts_with("Library move completed\n"));
    let result = json_stdout(&portcove(&source, &["--json", "library", "resume-move"]));
    assert!(text.contains(&format!(
        "Active library: {}",
        result["data"]["active_root"].as_str().unwrap()
    )));
    assert!(text.contains("Original retained: Yes"));
    let after = json_stdout(&portcove(&destination, &["--json", "library", "identity"]));
    assert_eq!(identity["data"]["id"], after["data"]["id"]);
    let resumed = portcove(&source, &["library", "resume-move"]);
    assert!(human_stdout(&resumed).starts_with("Library move completed\n"));
    let aborted = portcove(&source, &["library", "abort-move"]);
    assert_eq!(aborted.status.code(), Some(14));
    let machine_abort = portcove(&source, &["--json", "library", "abort-move"]);
    assert_eq!(aborted.status.code(), machine_abort.status.code());
    assert!(!aborted.stderr.is_empty());
    assert!(aborted.stdout.is_empty());
    assert_eq!(json_stdout(&machine_abort)["ok"], false);
    assert_eq!(
        after,
        json_stdout(&portcove(&destination, &["--json", "library", "identity"]))
    );
}

struct CliImportFixture {
    _temporary: tempfile::TempDir,
    destination: std::path::PathBuf,
    metadata: std::path::PathBuf,
    content: std::path::PathBuf,
    plan: Value,
}

impl CliImportFixture {
    fn new() -> Self {
        let temporary = tempfile::tempdir().unwrap();
        let source = temporary.path().join("source");
        let metadata = temporary.path().join("metadata.json");
        let content = temporary.path().join("copied-content");
        let destination = temporary.path().join("restored");
        let exported = portcove(
            &source,
            &[
                "--json",
                "library",
                "export",
                "--output",
                metadata.to_str().unwrap(),
            ],
        );
        assert!(exported.status.success());
        std::fs::create_dir_all(content.join("user/example")).unwrap();
        std::fs::write(content.join("user/example/save.bin"), b"synthetic save").unwrap();
        let args = vec![
            "--json",
            "library",
            "import",
            metadata.to_str().unwrap(),
            content.to_str().unwrap(),
        ];
        let planned = portcove(&destination, &args);
        assert!(planned.status.success(), "{planned:?}");
        assert!(!destination.exists());
        assert!(!content.join("portcove.sqlite3").exists());
        let document = json_stdout(&planned);
        Self {
            _temporary: temporary,
            destination,
            metadata,
            content,
            plan: document,
        }
    }

    fn arguments(&self) -> [&str; 5] {
        [
            "--json",
            "library",
            "import",
            self.metadata.to_str().unwrap(),
            self.content.to_str().unwrap(),
        ]
    }

    fn apply(&self) {
        let mut args = self.arguments().to_vec();
        args.extend([
            "--apply",
            "--expected-plan",
            self.plan["data"]["plan_sha256"].as_str().unwrap(),
        ]);
        let restored = portcove(&self.destination, &args);
        assert!(restored.status.success(), "{restored:?}");
        assert_eq!(json_stdout(&restored)["data"]["completed"], true);
        assert_eq!(
            std::fs::read(self.destination.join("user/example/save.bin")).unwrap(),
            b"synthetic save"
        );
    }
}

#[test]
fn library_import_is_read_only_until_reviewed() {
    let fixture = CliImportFixture::new();
    let mut args = fixture.arguments().to_vec();
    args.push("--apply");
    assert_eq!(portcove(&fixture.destination, &args).status.code(), Some(2));
    assert!(!fixture.destination.exists());
    assert!(!fixture.content.join("portcove.sqlite3").exists());
}

#[test]
fn reviewed_library_import_is_usable_by_a_fresh_cli() {
    let fixture = CliImportFixture::new();
    let original = fixture._temporary.path().join("source");
    let before = json_stdout(&portcove(&original, &["--json", "library", "identity"]));
    fixture.apply();
    let after = json_stdout(&portcove(
        &fixture.destination,
        &["--json", "library", "identity"],
    ));
    assert_ne!(before["data"]["id"], after["data"]["id"]);
    assert_eq!(
        before,
        json_stdout(&portcove(&original, &["--json", "library", "identity"]))
    );
    let fresh = portcove(&fixture.destination, &["--json", "library", "export"]);
    assert!(fresh.status.success());
}

#[test]
fn completed_library_import_resumes_idempotently_and_cannot_be_aborted() {
    let fixture = CliImportFixture::new();
    fixture.apply();
    let resumed = portcove(
        &fixture.destination,
        &["--json", "library", "resume-import"],
    );
    assert!(resumed.status.success(), "{resumed:?}");
    assert_eq!(json_stdout(&resumed)["command"], "library.resume_import");
    assert!(
        !portcove(&fixture.destination, &["--json", "library", "abort-import"])
            .status
            .success()
    );
}

#[test]
fn library_metadata_export_is_versioned_and_does_not_replace_an_existing_file() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let output = portcove(&library, &["--json", "library", "export"]);
    assert!(output.status.success());
    let metadata = json_stdout(&output);
    assert_eq!(metadata["command"], "library.export");
    assert_eq!(metadata["data"]["schema_version"], 3);
    assert_eq!(
        metadata["data"]["content_roots"].as_array().unwrap().len(),
        6
    );
    assert!(
        metadata["data"]["source_references"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let file = temporary.path().join("library.json");
    let args = [
        "--json",
        "library",
        "export",
        "--output",
        file.to_str().unwrap(),
    ];
    let written = portcove(&library, &args);
    assert!(written.status.success());
    assert_eq!(
        json_stdout(&written)["data"]["sha256"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    let contents = std::fs::read(&file).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&contents).unwrap()["schema_version"],
        3
    );
    assert!(!portcove(&library, &args).status.success());
    assert_eq!(std::fs::read(file).unwrap(), contents);
}

#[test]
fn source_relink_requires_a_current_plan_and_preserves_registered_content() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let original = temporary.path().join("original.z64");
    let relocated = temporary.path().join("relocated.z64");
    std::fs::write(&original, b"\x80\x37\x12\x40synthetic source fixture").unwrap();
    std::fs::copy(&original, &relocated).unwrap();
    let added = portcove(
        &library,
        &[
            "--json",
            "source",
            "add",
            "star-fox-64",
            original.to_str().unwrap(),
        ],
    );
    assert!(added.status.success());
    let added = json_stdout(&added);
    assert_eq!(added["data"]["observed_identity"]["schema_version"], 1);
    assert_eq!(
        added["data"]["observed_identity"]["digests"][0]["algorithm"],
        "sha1"
    );
    let args = [
        "--json",
        "source",
        "relink",
        "star-fox-64",
        relocated.to_str().unwrap(),
    ];
    let plan = json_stdout(&portcove(&library, &args));
    assert_eq!(plan["command"], "source.relink");
    assert_eq!(plan["data"]["original"]["path"], original.to_str().unwrap());
    assert_eq!(
        plan["data"]["replacement"]["observed_identity"],
        plan["data"]["original"]["observed_identity"]
    );
    let fingerprint = plan["data"]["preview_sha256"].as_str().unwrap();
    assert_eq!(fingerprint.len(), 64);
    let mut apply = args.to_vec();
    apply.push("--apply");
    let missing_plan = portcove(&library, &apply);
    assert_eq!(missing_plan.status.code(), Some(2));
    assert_eq!(json_stdout(&missing_plan)["error"]["code"], "usage");
    apply.extend(["--expected-plan", fingerprint]);
    std::fs::write(&relocated, b"changed synthetic bytes").unwrap();
    let rejected = portcove(&library, &apply);
    assert!(!rejected.status.success());
    assert_eq!(json_stdout(&rejected)["error"]["code"], "source_invalid");
    let unchanged = json_stdout(&portcove(&library, &["--json", "source", "list"]));
    assert_eq!(unchanged["data"][0]["path"], original.to_str().unwrap());
    std::fs::copy(&original, &relocated).unwrap();
    std::fs::remove_file(original).unwrap();
    let applied = portcove(&library, &apply);
    assert!(applied.status.success(), "{applied:?}");
    let result = json_stdout(&applied);
    assert_eq!(result["command"], "source.relink");
    assert_eq!(result["data"]["path"], relocated.to_str().unwrap());
    assert_eq!(result["data"]["sha256"], plan["data"]["original"]["sha256"]);
    assert_eq!(
        result["data"]["observed_identity"],
        plan["data"]["replacement"]["observed_identity"]
    );
}

#[test]
fn source_reuse_compiled_reader_retains_baseline_and_informational_edition_limits() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let source = temporary.path().join("controlled.z64");
    let bytes = b"\x80\x37\x12\x40synthetic registered-source reuse fixture";
    std::fs::write(&source, bytes).unwrap();
    let added = portcove(
        &library,
        &[
            "--json",
            "source",
            "add",
            "majoras-mask",
            source.to_str().unwrap(),
        ],
    );
    assert!(added.status.success(), "{added:?}");
    let before = json_stdout(&portcove(&library, &["--json", "source", "list"]))["data"].clone();
    let result = portcove(&library, &["--json", "source", "reuse", "majoras-mask"]);
    assert!(result.status.success(), "{result:?}");
    let result = json_stdout(&result);
    assert_eq!(result["schema_version"], portcove_core::API_SCHEMA_VERSION);
    assert_eq!(result["command"], "source.reuse");
    assert_eq!(result["data"]["reference"]["profile_id"], "majoras-mask");
    assert_eq!(
        result["data"]["reference"]["reference_sha256"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    for port in ["2ship2harkinian", "zelda64-recomp"] {
        let app = result["data"]["applications"]
            .as_array()
            .unwrap()
            .iter()
            .find(|app| app["port_id"] == port)
            .unwrap();
        assert_eq!(
            app["compatibility"], "potential",
            "inert synthetic bytes are not a known original"
        );
        let inspected = result["data"]["inspection"]["applications"]
            .as_array()
            .unwrap()
            .iter()
            .find(|app| app["port_id"] == port)
            .unwrap();
        assert_eq!(inspected["contract"]["admission_mode"], "informational");
        assert!(inspected["contract"]["evidence_gap"].is_string());
    }
    assert_eq!(
        json_stdout(&portcove(&library, &["--json", "source", "list"]))["data"],
        before
    );
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    let capabilities = json_stdout(&portcove(&library, &["--json", "capabilities"]));
    assert!(
        capabilities["data"]["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| command == "source.reuse")
    );
}

#[test]
fn source_inspect_is_read_only_complete_and_equivalent_across_output_modes() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let source = temporary.path().join("selected.z64");
    std::fs::write(&source, b"\x80\x37\x12\x40synthetic source fixture").unwrap();
    let added = portcove(
        &library,
        &[
            "--json",
            "source",
            "add",
            "star-fox-64",
            source.to_str().unwrap(),
        ],
    );
    assert!(added.status.success(), "{added:?}");

    let json = json_stdout(&portcove(
        &library,
        &["--json", "source", "inspect", "star-fox-64"],
    ));
    assert_eq!(json["schema_version"], portcove_core::API_SCHEMA_VERSION);
    assert_eq!(json["command"], "source.inspect");
    assert_eq!(json["data"]["schema_version"], 1);
    assert_eq!(json["data"]["health"], "current");
    assert_eq!(json["data"]["state_code"], "accepted_identity_unknown");
    assert_eq!(
        json["data"]["inspection"]["assessment"]["health"],
        "current"
    );
    assert!(json["data"]["expected_identity"]["variants"].is_array());
    assert!(json["data"]["applications"].is_array());
    assert!(json["data"]["evidence"].is_array());
    let actual_sha256 = json["data"]["inspection"]["observed_digests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|digest| digest["algorithm"] == "sha256")
        .unwrap()["value"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(actual_sha256.len(), 64);

    let jsonl = json_stdout(&portcove(
        &library,
        &["--jsonl", "source", "inspect", "star-fox-64"],
    ));
    assert_eq!(jsonl["type"], "result");
    assert_eq!(jsonl["data"], json["data"]);

    let human = portcove(&library, &["source", "inspect", "star-fox-64"]);
    assert!(human.status.success(), "{human:?}");
    let human = String::from_utf8(human.stdout).unwrap();
    let profile_name = format!(
        "Source inspection: {} (star-fox-64)",
        json["data"]["expected_identity"]["label"].as_str().unwrap()
    );
    let next_step = format!(
        "Next step: {}",
        json["data"]["next_action"].as_str().unwrap()
    );
    for text in [
        &profile_name,
        "State: accepted_identity_unknown",
        "Observed identities:",
        "Expected identity:",
        "Reviewed port requirements:",
        &next_step,
        &actual_sha256,
    ] {
        assert!(human.contains(text), "missing {text:?} in {human}");
    }

    let verified = json_stdout(&portcove(
        &library,
        &["--json", "source", "verify", "star-fox-64"],
    ));
    assert_eq!(verified["data"]["inspection"], json["data"]);

    std::fs::write(&source, b"changed synthetic source fixture").unwrap();
    let changed = json_stdout(&portcove(
        &library,
        &["--json", "source", "inspect", "star-fox-64"],
    ));
    assert_eq!(changed["data"]["health"], "changed");
    assert_eq!(changed["data"]["state_code"], "source_changed");
    assert_ne!(
        changed["data"]["registered"]["sha256"],
        changed["data"]["inspection"]["observed_digests"][1]["value"]
    );

    std::fs::remove_file(&source).unwrap();
    let missing = json_stdout(&portcove(
        &library,
        &["--json", "source", "inspect", "star-fox-64"],
    ));
    assert_eq!(missing["data"]["health"], "missing");
    assert_eq!(missing["data"]["state_code"], "source_missing");
    assert!(missing["data"]["inspection"].is_null());
    assert!(missing["data"]["problem"]["code"].is_string());
}

#[test]
fn source_discovery_requires_explicit_scope_and_never_registers_implicitly() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let source_root = temporary.path().join("sources");
    std::fs::create_dir(&source_root).unwrap();
    std::fs::write(source_root.join("candidate.z64"), b"synthetic source").unwrap();
    let missing = portcove(
        &library,
        &[
            "--json",
            "source",
            "discover",
            "--root",
            source_root.to_str().unwrap(),
        ],
    );
    assert_eq!(missing.status.code(), Some(2));
    let result = portcove(
        &library,
        &[
            "--jsonl",
            "source",
            "discover",
            "--root",
            source_root.to_str().unwrap(),
            "--profile",
            "mario-kart-64",
            "--max-hash-bytes",
            "1",
        ],
    );
    assert!(result.status.success(), "{result:?}");
    let output = std::str::from_utf8(&result.stdout).unwrap();
    let events = output
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    let started = &events[0];
    assert_eq!(started["schema_version"], 3);
    assert_eq!(started["type"], "started");
    let id = started["operation_id"].as_str().unwrap();
    assert!(events.iter().any(|row| row["operation_id"] == id
        && row["type"] == "finished"
        && row["result"] == "succeeded"));
    let data = events.last().unwrap();
    assert_eq!(data["type"], "result");
    assert_eq!(data["ok"], true);
    assert_eq!(data["command"], "source.discover");
    assert_eq!(data["data"]["hash_bytes"], 0);
    assert_eq!(data["data"]["candidates"], serde_json::json!([]));
    assert_eq!(
        data["data"]["limits_reached"],
        serde_json::json!(["hash_bytes"])
    );
    let sources = portcove(&library, &["--json", "source", "list"]);
    assert_eq!(json_stdout(&sources)["data"], serde_json::json!([]));
    assert_eq!(
        std::fs::read(source_root.join("candidate.z64")).unwrap(),
        b"synthetic source"
    );
    let refused = portcove(
        &library,
        &[
            "--json",
            "source",
            "add",
            "star-fox-64",
            source_root.join("candidate.z64").to_str().unwrap(),
            "--expected-sha256",
            &"a".repeat(64),
        ],
    );
    assert!(!refused.status.success());
    assert_eq!(
        json_stdout(&portcove(&library, &["--json", "source", "list"]))["data"],
        serde_json::json!([])
    );
}

#[test]
fn human_saved_scan_readback_preserves_recorded_partial_and_unavailable_coverage() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let available = temporary.path().join("available");
    let unavailable = temporary.path().join("unavailable");
    for root in [&available, &unavailable] {
        std::fs::create_dir(root).unwrap();
        let added = portcove(
            &library,
            &["--json", "source", "roots", "add", root.to_str().unwrap()],
        );
        assert!(added.status.success(), "{added:?}");
    }
    std::fs::remove_dir(&unavailable).unwrap();
    std::fs::write(available.join("first.fixture"), b"first original").unwrap();
    std::fs::write(available.join("second.fixture"), b"second original").unwrap();
    std::fs::write(available.join("third.fixture"), b"third original").unwrap();
    let immediate = portcove(&library, &["source", "roots", "scan", "--max-entries", "1"]);
    assert!(immediate.status.success(), "{immediate:?}");
    let immediate = String::from_utf8(immediate.stdout).unwrap();
    assert!(immediate.contains("Scan limits reached: entries; results may be incomplete."));
    assert!(immediate.contains("Unavailable folders at scan: 1."));
    assert!(immediate.contains("does not mean its files were deleted"));
    assert!(!immediate.contains(available.to_str().unwrap()));
    assert!(!immediate.contains(unavailable.to_str().unwrap()));
    let saved = portcove(&library, &["source", "roots", "snapshot"]);
    assert!(saved.status.success(), "{saved:?}");
    assert_eq!(immediate, String::from_utf8(saved.stdout).unwrap());
    assert_eq!(
        json_stdout(&portcove(&library, &["--json", "source", "list"]))["data"],
        serde_json::json!([])
    );
    let first_batch = json_stdout(&portcove(
        &library,
        &["--json", "source", "roots", "snapshot"],
    ));
    assert_eq!(first_batch["data"]["report"]["entries_examined"], 1);
    assert_eq!(first_batch["data"]["coverage"]["batches"], 1);
    assert_eq!(first_batch["data"]["coverage"]["can_resume"], true);
    let scan = json_stdout(&portcove(
        &library,
        &["--json", "source", "roots", "scan", "--max-entries", "1"],
    ));
    assert!(
        scan["data"]["report"]["limits_reached"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("entries"))
    );
    assert_eq!(scan["data"]["report"]["entries_examined"], 2);
    assert_eq!(scan["data"]["coverage"]["batches"], 2);
    assert_eq!(scan["data"]["coverage"]["can_resume"], true);
    let issues = scan["data"]["report"]["issues"].as_array().unwrap().len();
    assert!(issues > 0);
    assert_eq!(scan["data"]["report"]["issues_omitted"], 0);
    let before = json_stdout(&portcove(
        &library,
        &["--json", "source", "roots", "snapshot"],
    ));
    assert_eq!(before["data"]["freshness"], "inputs_match");
    let human = portcove(&library, &["source", "roots", "snapshot"]);
    assert!(human.status.success(), "{human:?}");
    let output = String::from_utf8(human.stdout).unwrap();
    assert!(output.contains("Scan limits reached: entries; results may be incomplete."));
    assert!(output.contains("Recorded scan limits: entries=1, depth=6,"));
    assert!(output.contains(&format!(
        "Scan issues: {issues} recorded, 0 additional omitted."
    )));
    assert!(output.contains("Unavailable folders at scan: 1."));
    assert!(output.contains("does not mean its files were deleted"));
    assert!(output.contains("file contents were not revalidated by this readback"));
    assert!(!output.contains(available.to_str().unwrap()));
    assert!(!output.contains(unavailable.to_str().unwrap()));
    let after = json_stdout(&portcove(
        &library,
        &["--json", "source", "roots", "snapshot"],
    ));
    assert_eq!(after["data"], before["data"]);
    assert_eq!(
        std::fs::read(available.join("first.fixture")).unwrap(),
        b"first original"
    );
    assert_eq!(
        std::fs::read(available.join("second.fixture")).unwrap(),
        b"second original"
    );
    assert_eq!(
        std::fs::read(available.join("third.fixture")).unwrap(),
        b"third original"
    );
    let added = temporary.path().join("new-root");
    std::fs::create_dir(&added).unwrap();
    assert!(
        portcove(
            &library,
            &["--json", "source", "roots", "add", added.to_str().unwrap()]
        )
        .status
        .success()
    );
    let changed = portcove(&library, &["source", "roots", "snapshot"]);
    assert!(changed.status.success(), "{changed:?}");
    let output = String::from_utf8(changed.stdout).unwrap();
    assert!(
        output.contains("Recorded inputs changed; run source roots scan to refresh the evidence.")
    );
    assert!(output.contains("Unavailable folders at scan: 1."));
}

#[test]
fn human_saved_scan_completion_without_limits_keeps_machine_readback_unchanged() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let root = temporary.path().join("empty-root");
    std::fs::create_dir(&root).unwrap();
    let added = portcove(
        &library,
        &["--json", "source", "roots", "add", root.to_str().unwrap()],
    );
    assert!(added.status.success(), "{added:?}");
    let immediate = portcove(&library, &["source", "roots", "scan"]);
    assert!(immediate.status.success(), "{immediate:?}");
    let output = String::from_utf8(immediate.stdout).unwrap();
    assert!(output.starts_with("Game-file folder scan\n"));
    assert!(output.contains("No recorded scan limits reached."));
    assert!(output.contains("Unavailable folders at scan: 0."));
    assert!(output.contains("Candidates: 0"));
    assert!(!output.contains("scan is complete"));
    assert!(!output.contains(root.to_str().unwrap()));
    let before = json_stdout(&portcove(
        &library,
        &["--json", "source", "roots", "snapshot"],
    ));
    assert_eq!(before["command"], "source.roots.snapshot");
    assert_eq!(before["ok"], true);
    assert_eq!(
        before["data"]["report"]["candidates"],
        serde_json::json!([])
    );
    assert_eq!(
        before["data"]["report"]["limits_reached"],
        serde_json::json!([])
    );
    let saved = portcove(&library, &["source", "roots", "snapshot"]);
    assert!(saved.status.success(), "{saved:?}");
    assert_eq!(output, String::from_utf8(saved.stdout).unwrap());
    let after = json_stdout(&portcove(
        &library,
        &["--json", "source", "roots", "snapshot"],
    ));
    assert_eq!(before, after);
    assert_eq!(
        json_stdout(&portcove(&library, &["--json", "source", "list"]))["data"],
        serde_json::json!([])
    );
}

#[test]
fn saved_game_file_roots_survive_unavailability_and_relink_by_stable_identity() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let first = temporary.path().join("first");
    let second = temporary.path().join("second");
    std::fs::create_dir(&first).unwrap();
    std::fs::create_dir(&second).unwrap();

    let added = json_stdout(&portcove(
        &library,
        &["--json", "source", "roots", "add", first.to_str().unwrap()],
    ));
    assert_eq!(added["command"], "source.roots.add");
    assert_eq!(added["data"]["availability"], "available");
    let first_id = added["data"]["id"].as_str().unwrap().to_owned();
    let duplicate = json_stdout(&portcove(
        &library,
        &["--json", "source", "roots", "add", first.to_str().unwrap()],
    ));
    assert_eq!(duplicate["data"]["id"], first_id);

    std::fs::remove_dir(&first).unwrap();
    let unavailable = json_stdout(&portcove(&library, &["--json", "source", "roots", "list"]));
    assert_eq!(unavailable["data"][0]["id"], first_id);
    assert_eq!(unavailable["data"][0]["availability"], "unavailable");

    let relinked = json_stdout(&portcove(
        &library,
        &[
            "--json",
            "source",
            "roots",
            "relink",
            &first_id,
            second.to_str().unwrap(),
        ],
    ));
    assert_eq!(relinked["command"], "source.roots.relink");
    assert_eq!(relinked["data"]["id"], first_id);
    assert_eq!(relinked["data"]["availability"], "available");

    let scan = json_stdout(&portcove(
        &library,
        &["--json", "source", "roots", "scan", "--max-entries", "4"],
    ));
    assert_eq!(scan["command"], "source.roots.scan");
    assert_eq!(scan["data"]["format_version"], 13);
    assert_eq!(scan["data"]["limits"]["max_entries"], 4);
    assert_eq!(scan["data"]["limits"]["max_depth"], 6);
    assert_eq!(scan["data"]["freshness"], "inputs_match");
    assert_eq!(scan["data"]["roots"][0]["id"], first_id);
    assert_eq!(scan["data"]["report"]["candidates"], serde_json::json!([]));
    assert_eq!(scan["data"]["report"]["entries_examined"], 0);
    assert_eq!(
        scan["data"]["report"]["limits_reached"],
        serde_json::json!([])
    );

    assert_eq!(scan["data"]["matches"]["exact_matches"], 0);
    assert_eq!(scan["data"]["matches"]["preview_complete"], true);
    let scan_id = scan["data"]["matches"]["scan_id"].as_str().unwrap();
    let matches = json_stdout(&portcove(
        &library,
        &[
            "--json",
            "source",
            "roots",
            "matches",
            "--limit",
            "8",
            "--root",
            &first_id,
            "--scan-id",
            scan_id,
        ],
    ));
    assert_eq!(matches["command"], "source.roots.matches");
    assert_eq!(matches["data"]["scan_id"], scan_id);
    assert_eq!(matches["data"]["kind"], "exact");
    assert_eq!(matches["data"]["total"], 0);
    assert_eq!(matches["data"]["candidates"], serde_json::json!([]));
    assert_eq!(matches["data"]["next_offset"], Value::Null);
    let refused = portcove(
        &library,
        &["--json", "source", "roots", "matches", "--limit", "0"],
    );
    assert!(!refused.status.success(), "{refused:?}");

    let snapshot = json_stdout(&portcove(
        &library,
        &["--json", "source", "roots", "snapshot"],
    ));
    assert_eq!(snapshot["command"], "source.roots.snapshot");
    assert_eq!(snapshot["data"]["freshness"], "inputs_match");
    assert_eq!(snapshot["data"]["limits"], scan["data"]["limits"]);
    assert_eq!(
        snapshot["data"]["completed_at"],
        scan["data"]["completed_at"]
    );

    let streamed = portcove(&library, &["--jsonl", "source", "roots", "scan"]);
    assert!(streamed.status.success(), "{streamed:?}");
    let events = std::str::from_utf8(&streamed.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    let operation_id = events
        .iter()
        .find(|event| event["type"] == "started")
        .unwrap()["operation_id"]
        .clone();
    assert!(events.iter().any(|event| {
        event["type"] == "finished"
            && event["operation_id"] == operation_id
            && event["result"] == "succeeded"
    }));
    assert_eq!(events.last().unwrap()["type"], "result");
    assert_eq!(events.last().unwrap()["command"], "source.roots.scan");
    assert_eq!(events.last().unwrap()["data"]["freshness"], "inputs_match");
    assert_eq!(
        events.last().unwrap()["data"]["limits"]["max_entries"],
        10_000
    );

    std::fs::remove_dir(&second).unwrap();
    let stale = json_stdout(&portcove(
        &library,
        &["--json", "source", "roots", "snapshot"],
    ));
    assert_eq!(stale["data"]["freshness"], "inputs_changed");

    let removed = json_stdout(&portcove(
        &library,
        &["--json", "source", "roots", "remove", &first_id],
    ));
    assert_eq!(removed["data"]["root_id"], first_id);
    assert_eq!(removed["data"]["removed"], true);
    assert_eq!(
        json_stdout(&portcove(&library, &["--json", "source", "roots", "list"],))["data"],
        serde_json::json!([])
    );
}

#[test]
fn source_inbox_controls_share_stable_scan_and_import_activity_ids() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    let profile = "opengoal-jak1-disc";

    let paths = json_stdout(&portcove(
        &library,
        &["--json", "source", "inbox", "path", profile],
    ));
    let profile_path = std::path::PathBuf::from(paths["data"]["profile"].as_str().unwrap());
    assert!(!profile_path.exists());

    let scan = json_stdout(&portcove(
        &library,
        &["--json", "source", "inbox", "scan", profile],
    ));
    assert_eq!(scan["schema_version"], portcove_core::API_SCHEMA_VERSION);
    assert_eq!(scan["command"], "source.inbox.scan");
    assert_eq!(scan["data"]["state"], "unresolved");
    let scan_id = scan["data"]["operation_id"].as_str().unwrap();
    let activity = json_stdout(&portcove(&library, &["--json", "activity"]));
    assert_eq!(activity["data"]["records"][0]["id"], scan_id);
    assert_eq!(
        activity["data"]["records"][0]["operation"],
        "discover_sources"
    );

    let original = temporary.path().join("original.iso");
    std::fs::write(&original, b"synthetic desktop and CLI parity source").unwrap();
    let original_text = original.to_str().unwrap();
    let plan = json_stdout(&portcove(
        &library,
        &[
            "--json",
            "source",
            "inbox",
            "import",
            profile,
            original_text,
        ],
    ));
    assert_eq!(plan["command"], "source.inbox.import");
    assert_eq!(plan["data"]["mode"], "copy");
    let fingerprint = plan["data"]["plan_sha256"].as_str().unwrap();
    let applied = json_stdout(&portcove(
        &library,
        &[
            "--json",
            "source",
            "inbox",
            "import",
            profile,
            original_text,
            "--apply",
            "--expected-plan",
            fingerprint,
        ],
    ));
    assert_eq!(applied["data"]["outcome"], "copied");
    assert!(original.exists());
    let destination =
        std::path::PathBuf::from(applied["data"]["registered"]["path"].as_str().unwrap());
    assert_eq!(
        std::fs::read(&destination).unwrap(),
        std::fs::read(&original).unwrap()
    );
    let import_id = applied["data"]["import_id"].as_str().unwrap();
    let activity = json_stdout(&portcove(&library, &["--json", "activity"]));
    assert!(
        activity["data"]["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == import_id && item["operation"] == "import_source")
    );

    let current = temporary.path().join("current.iso");
    std::fs::write(&current, b"synthetic current location source").unwrap();
    let current_text = current.to_str().unwrap();
    let current_plan = json_stdout(&portcove(
        &library,
        &[
            "--json",
            "source",
            "inbox",
            "import",
            profile,
            current_text,
            "--mode",
            "use-current-location",
        ],
    ));
    let current_fingerprint = current_plan["data"]["plan_sha256"].as_str().unwrap();
    let output = portcove(
        &library,
        &[
            "--jsonl",
            "source",
            "inbox",
            "import",
            profile,
            current_text,
            "--mode",
            "use-current-location",
            "--apply",
            "--expected-plan",
            current_fingerprint,
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let events = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    let started_id = events
        .iter()
        .find(|event| event["type"] == "started")
        .unwrap()["operation_id"]
        .as_str()
        .unwrap();
    let result = events.last().unwrap();
    assert_eq!(result["type"], "result");
    assert_eq!(result["data"]["import_id"], started_id);
    assert_eq!(result["data"]["outcome"], "registered_current_location");
    assert!(current.exists());

    let move_source = temporary.path().join("move.iso");
    std::fs::write(&move_source, b"synthetic unauthorized move source").unwrap();
    let move_text = move_source.to_str().unwrap();
    let move_plan = json_stdout(&portcove(
        &library,
        &[
            "--json", "source", "inbox", "import", profile, move_text, "--mode", "move",
        ],
    ));
    let rejected = portcove(
        &library,
        &[
            "--json",
            "--non-interactive",
            "source",
            "inbox",
            "import",
            profile,
            move_text,
            "--mode",
            "move",
            "--apply",
            "--expected-plan",
            move_plan["data"]["plan_sha256"].as_str().unwrap(),
        ],
    );
    assert_eq!(rejected.status.code(), Some(2));
    assert_eq!(json_stdout(&rejected)["error"]["code"], "usage");
    assert!(move_source.exists());
}

#[test]
fn catalog_list_has_human_output_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let catalog = human_stdout(&portcove(root.path(), &["catalog", "list"])).to_owned();
    assert!(catalog.starts_with("Ports ("));
    assert_eq!(
        catalog
            .lines()
            .nth(1)
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>(),
        ["PORT", "SUPPORT", "TIER", "CHANNELS"]
    );
    assert!(catalog.contains("Lighthouse (lighthouse)"));
    assert!(!catalog.trim_start().starts_with('['));
}

#[test]
fn port_status_has_human_output_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let status = human_stdout(&portcove(root.path(), &["status", "lighthouse"])).to_owned();
    assert!(status.starts_with("Status (1)\nPORT"));
    assert!(status.contains("lighthouse"));
    assert!(status.contains("Stable"));
    assert!(status.contains("Actions:"));
    assert!(status.contains("Launch [launch]: waiting for review (not_installed)"));
    assert!(
        status.contains("Remove managed versions [remove_managed]: not offered (not_installed)")
    );
    assert!(!status.trim_start().starts_with('{'));
    let machine = json_stdout(&portcove(root.path(), &["--json", "status", "lighthouse"]));
    assert_eq!(machine["schema_version"], portcove_core::API_SCHEMA_VERSION);
    assert_eq!(machine["data"]["channel"], "stable");
    assert_eq!(machine["data"]["port_actions"][2]["action"], "launch");
    assert_eq!(
        machine["data"]["port_actions"][2]["availability"],
        "waiting"
    );
}

#[test]
fn empty_library_lists_has_human_output_snapshot() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(
        human_stdout(&portcove(root.path(), &["source", "list"])),
        "No saved game-file or BIOS locations yet.\n",
    );
    assert_eq!(
        human_stdout(&portcove(root.path(), &["backup", "list", "lighthouse"])),
        "  Create backup [backup_create]: waiting for review (missing_data): No owned saves or settings are currently available to back up.\n  Restore backup [backup_restore]: waiting for review (missing_backup): No usable backup is currently available to review for restore.\nNo backups for Lighthouse (lighthouse).\n",
    );
    assert_eq!(
        human_stdout(&portcove(root.path(), &["activity"])),
        "No activity records.\n",
    );
}

#[test]
fn paths_has_human_output_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let paths = human_stdout(&portcove(root.path(), &["paths", "lighthouse"])).to_owned();
    assert!(paths.starts_with("Paths for Lighthouse (lighthouse)\nLibrary:"));
    assert!(paths.contains("\nSaves and settings:"));
}

#[test]
fn storage_has_human_output_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let storage = human_stdout(&portcove(root.path(), &["storage"])).to_owned();
    assert!(storage.starts_with("Library storage\nRoot:"));
    assert!(storage.contains("\nAvailable:"));
}

#[test]
fn doctor_has_human_output_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let doctor = human_stdout(&portcove(root.path(), &["doctor"])).to_owned();
    assert!(doctor.starts_with("Portcove doctor\nPlatform:"));
    assert!(doctor.contains("\nRepair review: no repair items were recorded."));
}

#[test]
fn catalog_show_has_human_output_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let port = human_stdout(&portcove(root.path(), &["catalog", "show", "lighthouse"])).to_owned();
    assert!(port.starts_with("Lighthouse (lighthouse)\nSupport tier:"));
    assert!(port.contains("\nProject: https://"));
}

#[test]
fn capabilities_has_human_output_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let capabilities = human_stdout(&portcove(root.path(), &["capabilities"])).to_owned();
    assert!(capabilities.starts_with("Portcove "));
    assert!(capabilities.contains(&format!(
        " capabilities\nSchema: {}",
        portcove_core::API_SCHEMA_VERSION
    )));
    assert!(capabilities.contains("\nOperation event schema: 3"));
}

struct OutputFixture {
    _capacity_guard: std::sync::MutexGuard<'static, ()>,
    _temporary: tempfile::TempDir,
    library: std::path::PathBuf,
    destination: std::path::PathBuf,
    preview: serde_json::Value,
}

impl OutputFixture {
    fn new() -> Self {
        let _capacity_guard = CAPACITY_SENSITIVE_TEST.lock().unwrap();
        let temporary = tempfile::tempdir().unwrap();
        let library = temporary.path().join("library");
        let destination = temporary.path().join("future-games");
        let destination_text = destination.to_str().unwrap();

        let preview = json_stdout(&portcove(
            &library,
            &[
                "--json",
                "output",
                "preview",
                "lighthouse",
                destination_text,
            ],
        ));
        assert_eq!(preview["command"], "output.preview");
        assert_eq!(preview["data"]["ownership"], "unclaimed");
        assert_eq!(preview["data"]["availability"], "available");
        assert_eq!(preview["data"]["moves_existing_install"], false);
        assert!(!destination.exists());
        Self {
            _capacity_guard,
            _temporary: temporary,
            library,
            destination,
            preview,
        }
    }

    fn apply(&self) {
        let library = &self.library;
        let destination = &self.destination;
        let destination_text = destination.to_str().unwrap();
        let preview = &self.preview;
        let fingerprint = preview["data"]["preview_sha256"].as_str().unwrap();
        let applied = json_stdout(&portcove(
            library,
            &[
                "--json",
                "output",
                "set",
                "lighthouse",
                destination_text,
                "--expected-preview",
                fingerprint,
                "--yes",
            ],
        ));
        assert_eq!(applied["command"], "output.set");
        assert_eq!(applied["ok"], true, "{applied}");
        assert_eq!(
            applied["data"]["effective_output_directory"],
            preview["data"]["proposed"]["effective_output_directory"]
        );
        assert!(!destination.exists());
    }
}

#[test]
fn output_preview_agrees_across_modes() {
    let fixture = OutputFixture::new();
    let library = &fixture.library;
    let destination_text = fixture.destination.to_str().unwrap();
    let fingerprint = fixture.preview["data"]["preview_sha256"].as_str().unwrap();
    let human_preview = human_stdout(&portcove(
        library,
        &["output", "preview", "lighthouse", destination_text],
    ))
    .to_owned();
    assert!(human_preview.starts_with("Install folder preview for Lighthouse (lighthouse)\n"));
    assert!(human_preview.contains(fingerprint));
    let jsonl_preview = json_stdout(&portcove(
        library,
        &[
            "--jsonl",
            "output",
            "preview",
            "lighthouse",
            destination_text,
        ],
    ));
    assert_eq!(jsonl_preview["type"], "result");
    assert_eq!(jsonl_preview["data"]["preview_sha256"], fingerprint);
}

#[test]
fn output_set_rejects_stale_review_and_show_agrees_across_modes() {
    let fixture = OutputFixture::new();
    let library = &fixture.library;
    let destination_text = fixture.destination.to_str().unwrap();
    let fingerprint = fixture.preview["data"]["preview_sha256"].as_str().unwrap();
    fixture.apply();
    let stale = portcove(
        library,
        &[
            "--json",
            "output",
            "set",
            "lighthouse",
            destination_text,
            "--expected-preview",
            fingerprint,
            "--yes",
        ],
    );
    assert_eq!(stale.status.code(), Some(14));
    assert_eq!(json_stdout(&stale)["error"]["code"], "conflict");

    let show = portcove(library, &["output", "show", "lighthouse"]);
    let human = human_stdout(&show);
    assert!(human.starts_with("Install folder for Lighthouse (lighthouse)\nEffective:"));
    assert!(human.contains("Existing installs are not moved"));
    let json_show = json_stdout(&portcove(
        library,
        &["--json", "output", "show", "lighthouse"],
    ));
    assert_eq!(json_show["command"], "output.show");
    let jsonl_show = json_stdout(&portcove(
        library,
        &["--jsonl", "output", "show", "lighthouse"],
    ));
    assert_eq!(jsonl_show["type"], "result");
    assert_eq!(jsonl_show["command"], "output.show");
}

#[test]
fn output_reapply_human_preserves_the_shared_contract() {
    let fixture = OutputFixture::new();
    let library = &fixture.library;
    let destination_text = fixture.destination.to_str().unwrap();
    fixture.apply();
    let set_again_preview = json_stdout(&portcove(
        library,
        &[
            "--json",
            "output",
            "preview",
            "lighthouse",
            destination_text,
        ],
    ));
    let set_again_fingerprint = set_again_preview["data"]["preview_sha256"]
        .as_str()
        .unwrap();
    let human_set = human_stdout(&portcove(
        library,
        &[
            "output",
            "set",
            "lighthouse",
            destination_text,
            "--expected-preview",
            set_again_fingerprint,
            "--yes",
        ],
    ))
    .to_owned();
    assert!(human_set.contains("existing installs will not move"));
}

#[test]
fn output_reapply_jsonl_preserves_the_shared_contract() {
    let fixture = OutputFixture::new();
    let library = &fixture.library;
    let destination_text = fixture.destination.to_str().unwrap();
    fixture.apply();
    let jsonl_set_preview = json_stdout(&portcove(
        library,
        &[
            "--json",
            "output",
            "preview",
            "lighthouse",
            destination_text,
        ],
    ));
    let jsonl_set_fingerprint = jsonl_set_preview["data"]["preview_sha256"]
        .as_str()
        .unwrap();
    let jsonl_set = json_stdout(&portcove(
        library,
        &[
            "--jsonl",
            "output",
            "set",
            "lighthouse",
            destination_text,
            "--expected-preview",
            jsonl_set_fingerprint,
            "--yes",
        ],
    ));
    assert_eq!(jsonl_set["type"], "result");
    assert_eq!(jsonl_set["command"], "output.set");
}

#[test]
fn output_reset_human_uses_the_reviewed_default() {
    let fixture = OutputFixture::new();
    let library = &fixture.library;
    fixture.apply();
    let reset_preview = json_stdout(&portcove(
        library,
        &["--jsonl", "output", "preview", "lighthouse"],
    ));
    assert_eq!(reset_preview["type"], "result");
    assert_eq!(reset_preview["data"]["reset_to_default"], true);
    let reset_fingerprint = reset_preview["data"]["preview_sha256"].as_str().unwrap();
    let human_reset = human_stdout(&portcove(
        library,
        &[
            "output",
            "reset",
            "lighthouse",
            "--expected-preview",
            reset_fingerprint,
            "--yes",
        ],
    ))
    .to_owned();
    assert!(human_reset.contains("existing installs will not move"));
}

#[test]
fn output_reset_jsonl_uses_the_reviewed_default() {
    let fixture = OutputFixture::new();
    let library = &fixture.library;
    fixture.apply();
    let jsonl_reset_preview = json_stdout(&portcove(
        library,
        &["--jsonl", "output", "preview", "lighthouse"],
    ));
    let jsonl_reset_fingerprint = jsonl_reset_preview["data"]["preview_sha256"]
        .as_str()
        .unwrap();
    let jsonl_reset = json_stdout(&portcove(
        library,
        &[
            "--jsonl",
            "output",
            "reset",
            "lighthouse",
            "--expected-preview",
            jsonl_reset_fingerprint,
            "--yes",
        ],
    ));
    assert_eq!(jsonl_reset["type"], "result");
    assert_eq!(jsonl_reset["command"], "output.reset");
}

#[test]
fn output_reset_json_uses_the_reviewed_default() {
    let fixture = OutputFixture::new();
    let library = &fixture.library;
    fixture.apply();
    let json_reset_preview = json_stdout(&portcove(
        library,
        &["--json", "output", "preview", "lighthouse"],
    ));
    let json_reset_fingerprint = json_reset_preview["data"]["preview_sha256"]
        .as_str()
        .unwrap();
    let reset = json_stdout(&portcove(
        library,
        &[
            "--json",
            "output",
            "reset",
            "lighthouse",
            "--expected-preview",
            json_reset_fingerprint,
            "--yes",
        ],
    ));
    assert_eq!(reset["command"], "output.reset");
    assert_eq!(reset["data"]["selection_source"], "library_default");
}

#[test]
fn capabilities_are_one_clean_versioned_json_document() {
    let root = tempfile::tempdir().unwrap();
    let output = portcove(root.path(), &["--json", "capabilities"]);

    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let response = json_stdout(&output);
    assert_eq!(
        response["schema_version"],
        portcove_core::API_SCHEMA_VERSION
    );
    assert_eq!(response["ok"], true);
    assert_eq!(response["command"], "capabilities");
    assert!(response["error"].is_null());
    assert_eq!(
        response["data"]["schema_version"],
        portcove_core::API_SCHEMA_VERSION
    );
    assert_eq!(response["data"]["operation_event_schema_version"], 3);
    assert!(
        response["data"]["commands"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("installation.review"))
    );
    assert!(
        response["data"]["commands"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("library.identity"))
    );
    assert!(
        response["data"]["commands"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("source.roots"))
    );
    assert!(
        response["data"]["commands"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("source.roots.scan"))
    );
    assert_eq!(
        response["data"]["raw_stream_commands"],
        serde_json::json!(["exec"])
    );
    assert_eq!(
        response["data"]["product_version"],
        env!("CARGO_PKG_VERSION")
    );
}

#[test]
fn capabilities_include_the_registered_public_command_paths() {
    let root = tempfile::tempdir().unwrap();
    let response = json_stdout(&portcove(root.path(), &["--json", "capabilities"]));
    let commands = response["data"]["commands"].as_array().unwrap();
    for id in [
        "dat.list",
        "dat.add",
        "dat.remove",
        "output.show",
        "output.preview",
        "external.select-preview",
        "catalog.inspect-package-shape",
    ] {
        let mut args: Vec<_> = id.split('.').collect();
        args.push("--help");
        assert!(portcove(root.path(), &args).status.success(), "{id}");
        assert!(commands.iter().any(|value| value == id), "{id}");
    }
    assert!(commands.iter().any(|value| value == "remove.preview"));
    assert!(commands.iter().all(|value| value != "remove-preview"));
    assert!(commands.iter().any(|value| value == "external.review"));
    assert!(!commands.iter().any(|value| {
        value
            .as_str()
            .unwrap()
            .starts_with("installation.qualification-")
    }));
    let unique: std::collections::HashSet<_> = commands
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    assert_eq!(unique.len(), commands.len());
    for old in portcove_core::CapabilityDocument::current().commands {
        assert!(
            unique.contains(old.as_str()),
            "previous CLI capability {old}"
        );
    }
}

#[test]
fn command_errors_keep_the_machine_envelope_and_stable_exit_code() {
    let root = tempfile::tempdir().unwrap();
    let output = portcove(
        root.path(),
        &["--json", "catalog", "show", "not-a-portcove-port"],
    );

    assert_eq!(output.status.code(), Some(4));
    assert!(output.stderr.is_empty());
    let response = json_stdout(&output);
    assert_eq!(
        response["schema_version"],
        portcove_core::API_SCHEMA_VERSION
    );
    assert_eq!(response["ok"], false);
    assert_eq!(response["command"], "catalog.show");
    assert!(response["data"].is_null());
    assert_eq!(response["error"]["code"], "not_found");
}

#[test]
fn parser_errors_are_structured_for_machine_callers() {
    let root = tempfile::tempdir().unwrap();
    let library = root.path().join("must-not-be-opened");
    let output = portcove(&library, &["--json", "not-a-command"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stderr.is_empty());
    assert!(!library.exists());
    let response = json_stdout(&output);
    assert_eq!(
        response["schema_version"],
        portcove_core::API_SCHEMA_VERSION
    );
    assert_eq!(response["ok"], false);
    assert_eq!(response["command"], "cli");
    assert_eq!(response["error"]["code"], "usage");
    assert!(
        response["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unrecognized subcommand")
    );
}

#[test]
fn jsonl_read_commands_end_with_one_result_event() {
    let root = tempfile::tempdir().unwrap();
    let output = portcove(root.path(), &["--jsonl", "capabilities"]);

    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let response = json_stdout(&output);
    assert_eq!(
        response["schema_version"],
        portcove_core::API_SCHEMA_VERSION
    );
    assert_eq!(response["type"], "result");
    assert_eq!(response["ok"], true);
    assert_eq!(response["command"], "capabilities");
}

#[test]
fn exec_rejects_machine_output_before_starting_a_game() {
    let root = tempfile::tempdir().unwrap();
    let output = portcove(root.path(), &["--json", "exec", "lighthouse"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stderr.is_empty());
    let response = json_stdout(&output);
    assert_eq!(response["ok"], false);
    assert_eq!(response["command"], "exec");
    assert_eq!(response["error"]["code"], "usage");
    assert!(
        response["error"]["message"]
            .as_str()
            .unwrap()
            .contains("inherits the game's streams")
    );
}

#[test]
fn about_is_branded_for_people_and_structured_for_automation_without_opening_a_library() {
    let root = tempfile::tempdir().unwrap();
    let human_library = root.path().join("human-library");
    let human = portcove(&human_library, &["about"]);

    assert!(human.status.success());
    assert!(human.stderr.is_empty());
    assert!(!human_library.exists());
    let human_stdout = std::str::from_utf8(&human.stdout).unwrap();
    assert!(human_stdout.starts_with("Portcove "));
    assert!(human_stdout.contains("Manage native game ports from a local Portcove library."));

    let machine_library = root.path().join("machine-library");
    let machine = portcove(&machine_library, &["--json", "about"]);

    assert!(machine.status.success());
    assert!(machine.stderr.is_empty());
    assert!(!machine_library.exists());
    let response = json_stdout(&machine);
    assert_eq!(response["ok"], true);
    assert_eq!(response["command"], "about");
    assert_eq!(response["data"]["product"], "Portcove");
    assert_eq!(
        response["data"]["description"],
        "Install, update, and play native game ports."
    );
}

#[test]
fn status_disclosure_explains_real_core_decisions_without_changing_machine_output() {
    let root = tempfile::tempdir().unwrap();
    let port = offered_libultraship_port("lighthouse");
    let machine = json_stdout(&portcove(root.path(), &["--json", "status", port]));
    let stream = json_stdout(&portcove(root.path(), &["--jsonl", "status", port]));
    assert_eq!(machine["schema_version"], portcove_core::API_SCHEMA_VERSION);
    assert_eq!(stream["type"], "result");
    assert_eq!(machine["data"], stream["data"]);
    let install = machine["data"]["port_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|assessment| assessment["action"] == "install")
        .unwrap();
    assert_eq!(install["availability"], "waiting");
    assert_eq!(install["reason"], "missing_source");
    let output = portcove(root.path(), &["status", port]);
    let human = human_stdout(&output);
    assert!(
        human.contains(
            "Install [install]: waiting for review (missing_source): Add the required game files with source add."
        ),
        "actual CLI output has no explanation for the core's missing-game-files decision:\n{human}"
    );
    assert!(human.contains("EXTERNAL (USER-OWNED)"), "{human}");
}

/// `preferred` when the embedded catalog offers it on this host, otherwise the
/// first source-backed stable port with the same adapter that does. The real
/// CLI reads the embedded catalog, so a host the preferred port does not ship
/// for (macOS) needs a sibling of the same shape rather than a skipped case.
fn offered_libultraship_port(preferred: &str) -> &'static str {
    static CATALOG: std::sync::OnceLock<portcove_core::Catalog> = std::sync::OnceLock::new();
    let catalog = CATALOG.get_or_init(|| portcove_core::Catalog::embedded().unwrap());
    let platform = portcove_core::Platform::current().unwrap();
    let adapter = catalog.port(preferred).unwrap().adapter;
    catalog
        .ports()
        .iter()
        .filter(|port| {
            port.adapter == adapter
                && port.source_profile.is_some()
                && port.platforms.contains(&platform)
                && port
                    .channels
                    .contains(&portcove_core::ReleaseChannel::Stable)
        })
        .min_by_key(|port| port.id != preferred)
        .unwrap()
        .id
        .as_str()
}

#[test]
fn status_disclosure_all_ports_keeps_each_real_action_attached_to_its_port() {
    let root = tempfile::tempdir().unwrap();
    let machine = json_stdout(&portcove(root.path(), &["--json", "status"]));
    let stream = json_stdout(&portcove(root.path(), &["--jsonl", "status"]));
    assert_eq!(machine["schema_version"], portcove_core::API_SCHEMA_VERSION);
    assert_eq!(stream["type"], "result");
    assert_eq!(machine["data"], stream["data"]);
    let output = portcove(root.path(), &["status"]);
    let human = human_stdout(&output);
    let statuses = machine["data"].as_array().unwrap();
    assert!(!statuses.is_empty());
    let catalog = portcove_core::Catalog::embedded().unwrap();
    for status in statuses {
        let id = status["port_id"].as_str().unwrap();
        let name = &catalog.port(id).unwrap().name;
        let heading = format!("\n{name} ({id}):\n");
        let assessments = status["port_actions"].as_array();
        if assessments.is_none_or(|assessments| assessments.is_empty()) {
            assert!(!human.contains(&heading), "{id}: {human}");
            continue;
        }
        assert!(
            human.contains(&heading),
            "actual all-port CLI output omitted the core action group for {id}:\n{human}"
        );
        let group = human.split_once(&heading).unwrap().1;
        let group = group.split("\n\n").next().unwrap();
        for assessment in assessments.unwrap() {
            let reason = assessment["definition"]["reason"]
                .as_str()
                .or_else(|| assessment["reason"].as_str())
                .unwrap();
            let action_code = assessment["action"].as_str().unwrap();
            let action = match action_code {
                "install" => "Install",
                "register_external" => "Register existing installation",
                "launch" => "Launch",
                "remove_managed" => "Remove managed versions",
                "remove_external" => "Remove existing installation registration",
                "rollback" => "Restore previous release",
                "backup_create" => "Create backup",
                "backup_restore" => "Restore backup",
                "update" => "Update",
                unknown => panic!("unexpected machine action {unknown:?}"),
            };
            let availability = match assessment["availability"].as_str().unwrap() {
                "not_offered" => "not offered",
                "waiting" => "waiting for review",
                "held" => "held",
                "allowed" => "allowed",
                unknown => panic!("unexpected machine availability {unknown:?}"),
            };
            let prefix = format!("  {action} [{action_code}]: {availability} ({reason}): ");
            let explanation = group
                .lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .unwrap_or_else(|| panic!("{id}: {group}"));
            assert!(!explanation.trim().is_empty(), "{id}: {group}");
        }
    }
    let single = portcove(root.path(), &["status", "lighthouse"]);
    let single = human_stdout(&single);
    assert_eq!(
        single
            .split_once("\nLighthouse (lighthouse):\n")
            .unwrap()
            .1
            .trim(),
        human
            .split_once("\nLighthouse (lighthouse):\n")
            .unwrap()
            .1
            .split("\n\n")
            .next()
            .unwrap()
            .trim()
    );
}

#[test]
fn catalog_detail_shows_accepted_runtime_and_return_command_without_changing_machine_data() {
    let root = tempfile::tempdir().unwrap();
    let library = root.path().join("catalog-library");
    let player_file = root.path().join("synthetic-player-file.bin");
    let player_bytes = b"synthetic player bytes outside the selected library";
    std::fs::write(&player_file, player_bytes).unwrap();
    let id = "dkc2-recomp";
    let catalog = portcove_core::Catalog::embedded().unwrap();
    let port = catalog.port(id).unwrap();
    let expected = serde_json::to_value(port).unwrap();
    let mut machine_outputs = Vec::new();
    for mode in ["--json", "--jsonl"] {
        let output = portcove(&library, &[mode, "catalog", "show", id]);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let value = json_stdout(&output);
        assert_eq!(value["schema_version"], portcove_core::API_SCHEMA_VERSION);
        assert_eq!(value["command"], "catalog.show");
        assert_eq!(value["ok"], true);
        assert!(value["error"].is_null());
        assert_eq!(value["data"], expected);
        if mode == "--jsonl" {
            assert_eq!(value["type"], "result");
        }
        machine_outputs.push(value["data"].clone());
    }
    assert_eq!(machine_outputs[0], machine_outputs[1]);
    let output = portcove(&library, &["catalog", "show", id]);
    let human = human_stdout(&output);
    let runtime = &port.release.user_prepared[&portcove_core::Platform::WindowsX86_64];
    for fact in [
        format!("Accepted runtime (Windows (x64)): {}", runtime.version),
        format!("Package SHA-256: {}", runtime.archive_sha256),
        format!("Executable: {}", runtime.executable),
        format!("portcove external preview {id} \"<extracted-folder>\""),
    ] {
        assert!(
            human.contains(&fact),
            "catalog detail omitted {fact:?}:\n{human}"
        );
    }
    let package_prefix = format!("Package: {} (", runtime.archive_name);
    let package = human
        .lines()
        .find_map(|line| line.strip_prefix(&package_prefix))
        .expect("accepted runtime package must retain its exact archive name");
    let readable_size = package
        .strip_suffix(&format!("; {} bytes)", runtime.archive_size))
        .expect("accepted runtime package must retain its exact byte size");
    let (count, unit) = readable_size
        .split_once(' ')
        .expect("package size must include a readable count and unit");
    assert!(count.parse::<f64>().unwrap().is_finite());
    assert!(matches!(unit, "B" | "KiB" | "MiB" | "GiB" | "TiB"));
    assert!(human.contains("matching platform"));
    assert!(
        human
            .contains("Maintenance: user-owned; Portcove does not download or update this runtime")
    );
    assert!(human.contains("Preparation: Prepare the exact official v0.0.2 Windows runtime"));
    assert!(human.contains("Saves and settings: user-owned"));
    assert!(!human.contains("Accepted runtime (Linux"));
    assert!(!human.contains("Accepted runtime (macOS"));
    assert!(!human.contains("staged-source-portable"));
    assert_eq!(std::fs::read(&player_file).unwrap(), player_bytes);
}

#[test]
fn catalog_detail_preserves_managed_output_machine_reads_and_a_player_file() {
    let root = tempfile::tempdir().unwrap();
    let library = root.path().join("catalog-library");
    let player_file = root.path().join("synthetic-player-file.bin");
    let player_bytes = b"synthetic player bytes outside the selected library";
    std::fs::write(&player_file, player_bytes).unwrap();
    let catalog = portcove_core::Catalog::embedded().unwrap();
    for id in ["shipwright", "lighthouse"] {
        let output = portcove(&library, &["catalog", "show", id]);
        let human = human_stdout(&output);
        assert!(human.starts_with(&format!(
            "{} ({id})\nSupport tier:",
            catalog.port(id).unwrap().name
        )));
        assert!(human.contains("Project: https://"));
        assert!(!human.contains("Accepted runtime ("));
        assert!(!human.contains("portcove external preview"));
        assert!(!human.contains("Maintenance: user-owned"));
        let machine = portcove(&library, &["--json", "catalog", "show", id]);
        assert!(machine.status.success());
        let machine = json_stdout(&machine);
        assert_eq!(machine["schema_version"], portcove_core::API_SCHEMA_VERSION);
        assert_eq!(
            machine["data"],
            serde_json::to_value(catalog.port(id).unwrap()).unwrap()
        );
    }
    assert_eq!(std::fs::read(&player_file).unwrap(), player_bytes);
}

#[test]
fn doctor_explains_malformed_journals_without_recovery_or_mutation() {
    let temporary = tempfile::tempdir().unwrap();
    let library = temporary.path().join("library");
    drop(portcove_core::Library::open(&library).unwrap());
    let sentinel = library.join("retained-sentinel");
    std::fs::write(&sentinel, b"retained player bytes").unwrap();
    let run = |args: &[&str]| {
        Command::new(cli_binary())
            .arg("--library")
            .arg(&library)
            .env(
                "PORTCOVE_PREFERENCES",
                temporary.path().join("preferences.json"),
            )
            .env(
                "PORTCOVE_APPLICATION_RUNTIME_LOCK",
                temporary.path().join("runtime.lock"),
            )
            .env_remove("GITHUB_TOKEN")
            .env_remove("GH_TOKEN")
            .env_remove("PORTCOVE_GITHUB_TOKEN")
            .args(args)
            .output()
            .unwrap()
    };
    let db = rusqlite::Connection::open(library.join("portcove.sqlite3")).unwrap();
    db.execute_batch(
        "INSERT INTO lifecycle_operations(id,kind,port_id,phase,created_at,updated_at) VALUES
      ('valid-pending','install','zelda64-recomp','preparing',1,2),
      ('missing-payload','install','zelda64-recomp','prepared',3,4),
      ('bad-acquisition','acquire_update','zelda64-recomp','preparing',5,6);",
    )
    .unwrap();
    let rows = || {
        let mut q = db
            .prepare("SELECT * FROM lifecycle_operations ORDER BY rowid")
            .unwrap();
        q.query_map([], |row| {
            (0..row.as_ref().column_count())
                .map(|i| row.get::<_, rusqlite::types::Value>(i))
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
    };
    let before = rows();
    assert!(
        portcove_core::PortcoveService::new(portcove_core::Library::open(&library).unwrap())
            .is_err()
    );
    for args in [vec!["--json", "doctor"], vec!["--jsonl", "doctor"]] {
        let output = run(&args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        let value = json_stdout(&output);
        assert_eq!(value["ok"], true);
        let repair = &value["data"]["repair"];
        assert!(
            repair["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["operation_id"] == "valid-pending")
        );
        assert_eq!(repair["journal_diagnostics"]["enumeration_complete"], true);
        assert_eq!(
            repair["journal_diagnostics"]["problems"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert!(
            repair["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["kind"] == "malformed_journal")
        );
    }
    let human = run(&["doctor"]);
    let text = human_stdout(&human);
    assert!(text.contains("malformed journal"));
    assert!(text.contains("requires review"));
    assert!(!text.contains("no repairs needed"));
    assert_eq!(rows(), before);
    assert_eq!(std::fs::read(&sentinel).unwrap(), b"retained player bytes");
    assert!(
        portcove_core::PortcoveService::new(portcove_core::Library::open(&library).unwrap())
            .is_err()
    );

    db.execute_batch("ALTER TABLE lifecycle_operations RENAME TO retained_unreadable_journal")
        .unwrap();
    let output = run(&["--json", "doctor"]);
    assert!(!output.status.success());
    let failure = json_stdout(&output);
    assert_eq!(failure["ok"], false);
    assert!(failure["data"].is_null());
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM retained_unreadable_journal",
            [],
            |row| row.get::<_, i64>(0)
        )
        .unwrap(),
        3
    );
}
