//! Human-only adapters for CLI batch envelopes and task readback.
//! These functions never refresh state or change the serialized Core result.

use portcove_core::{
    Catalog, ErrorCode, ExternalRuntimeRecord, GhostshipRecoveryResult, GithubDeviceLoginResult,
    GithubDeviceLoginState, LaunchSessionOutcome, LaunchSessionPhase, LaunchSessionView,
    LibraryIdentity, LibrarySelection, LibrarySelectionSource, PortcoveError,
    PreparationCleanupPreview, RuntimeInspection, RuntimePrerequisiteReport, RuntimePresence,
    SourceInboxPaths, SourceInboxResolution, SourceInboxResolutionState, WindowsRuntime,
};
use schemars::JsonSchema;

use crate::{PortBatchOutcome, SourceBatchOutcome, human};

pub(crate) fn port_batch<T: JsonSchema>(
    label: &str,
    outcomes: &[PortBatchOutcome<T>],
    catalog: &Catalog,
    technical: bool,
    render: impl Fn(&T, &Catalog) -> String,
) -> String {
    if outcomes.is_empty() {
        return format!("{label}: no installed ports to process.");
    }
    let succeeded = outcomes.iter().filter(|item| item.ok).count();
    let deferrals = outcomes
        .iter()
        .filter(|item| !item.ok)
        .filter_map(|item| item.deferred.as_ref())
        .collect::<Vec<_>>();
    let deferred = deferrals.len();
    // The latest reset among deferred items is when all of them can be checked.
    let latest_reset = deferrals
        .iter()
        .filter(|deferral| deferral.resets_at.is_some())
        .max_by_key(|deferral| deferral.resets_at);
    let mut output = if deferred == 0 {
        format!(
            "{label}: {} ports; {succeeded} succeeded, {} did not succeed.\nEach result is independent.",
            outcomes.len(),
            outcomes.len() - succeeded,
        )
    } else {
        format!(
            "{label}: {} ports; {succeeded} succeeded, {} did not succeed, {deferred} not checked because a provider request limit was reached.\nEach result is independent. The next check starts with the ports not checked. {}",
            outcomes.len(),
            outcomes.len() - succeeded - deferred,
            deferral_reset(latest_reset.copied()),
        )
    };
    for item in outcomes {
        output.push_str(&format!(
            "\n\n{}\n",
            human::port_name(catalog, &item.port_id)
        ));
        match (&item.result, &item.error) {
            (Some(result), _) if item.ok => output.push_str(&render(result, catalog)),
            // Not checked, never a failure: the provider's refusal is a detail.
            (_, Some(error)) if item.deferred.is_some() => {
                output.push_str(&format!(
                    "Not checked: request limit. {}",
                    deferral_reset(item.deferred.as_ref())
                ));
                if technical {
                    output.push('\n');
                    output.push_str(&human::failure(error, technical));
                }
            }
            (_, Some(error)) => output.push_str(&human::failure(error, technical)),
            _ => output.push_str("No result was returned. Next step: Inspect this port's status and activity before trying again."),
        }
    }
    output
}

/// The reset sentence for a deferral: reported by the provider, estimated by
/// Portcove, or unknown.
fn deferral_reset(deferral: Option<&portcove_core::UpdateCheckDeferral>) -> String {
    match deferral.and_then(|deferral| Some((deferral.resets_at?, deferral.reset_reported))) {
        Some((resets_at, true)) => format!("Resets: {}.", human::utc_time(resets_at)),
        Some((resets_at, false)) => format!(
            "Resets: about {} (estimated by Portcove).",
            human::utc_time(resets_at)
        ),
        None => "The reset time is unknown.".to_owned(),
    }
}

pub(crate) fn source_batch(
    outcomes: &[SourceBatchOutcome],
    catalog: &Catalog,
    technical: bool,
) -> String {
    if outcomes.is_empty() {
        return "No registered game files to check. Next step: Use portcove source discover with the folders and profiles you want to search.".into();
    }
    let succeeded = outcomes.iter().filter(|item| item.ok).count();
    let mut output = format!(
        "Game-file checks: {} registrations; {succeeded} succeeded, {} did not succeed.",
        outcomes.len(),
        outcomes.len() - succeeded,
    );
    for item in outcomes {
        output.push_str(&format!(
            "\n\n{}\n",
            human::profile_name(catalog, &item.profile_id)
        ));
        match (&item.result, &item.error) {
            (Some(result), _) if item.ok => output.push_str(&human::source_inspection(&result.inspection)),
            (_, Some(error)) => output.push_str(&human::failure(error, technical)),
            _ => output.push_str("No check result was returned. Next step: Inspect the registration before trying again."),
        }
    }
    output
}

pub(crate) fn library_selection(selection: &LibrarySelection) -> String {
    let source = match selection.source {
        LibrarySelectionSource::Invocation => "This invocation (--library or PORTCOVE_LIBRARY)",
        LibrarySelectionSource::Saved => "Saved default",
        LibrarySelectionSource::PlatformDefault => "Platform default",
    };
    format!(
        "Selected library: {}\nSelection: {source}\nNext step: Use portcove library identity to read its durable identity and active location.",
        human::clean(&selection.root.display().to_string())
    )
}

pub(crate) fn library_identity(identity: &LibraryIdentity) -> String {
    format!(
        "Library identity: {}\nActive library: {}",
        human::clean(&identity.id),
        human::clean(&identity.root.display().to_string())
    )
}

pub(crate) fn device_login_result(result: &GithubDeviceLoginResult) -> String {
    let state = match result.state {
        GithubDeviceLoginState::Pending => "GitHub sign-in is waiting for authorization.",
        GithubDeviceLoginState::Complete => "GitHub sign-in completed.",
    };
    result.status.as_ref().map_or_else(
        || format!("{state}\nNext step: Use portcove auth status to inspect the current sign-in."),
        |status| format!("{state}\n{}", human::auth_status(status)),
    )
}

pub(crate) fn inbox_paths(paths: &SourceInboxPaths, catalog: &Catalog) -> String {
    let mut output = format!(
        "Game-file folder: {}",
        human::clean(&paths.root.display().to_string())
    );
    if let Some(profile) = &paths.profile_id {
        output.push_str(&format!(
            "\nRequired game files: {}",
            human::profile_name(catalog, profile)
        ));
    }
    if let Some(path) = &paths.profile {
        output.push_str(&format!(
            "\nProfile folder: {}",
            human::clean(&path.display().to_string())
        ));
    }
    output.push_str("\nShowing a folder does not register game files. Next step: Scan the profile folder with portcove source inbox scan PROFILE_ID.");
    output
}

pub(crate) fn inbox_resolution(result: &SourceInboxResolution, catalog: &Catalog) -> String {
    let state = match result.state {
        SourceInboxResolutionState::Registered => "Existing registration checked",
        SourceInboxResolutionState::ExactMatch => "Exact match selected",
        SourceInboxResolutionState::ApprovalRequired => "Review and approval required",
        SourceInboxResolutionState::Unresolved => "No game files selected",
        SourceInboxResolutionState::Conflict => "Multiple candidates need review",
        SourceInboxResolutionState::Incomplete => "Scan incomplete",
    };
    let mut output = format!(
        "Game-file folder scan: {state}\nRequired game files: {}\nActivity: {}\nExamined: {} entries; {} candidates checked; {} hashed\nCandidates returned: {}\nSkipped symbolic links: {}\nReported issues: {} ({} omitted)\nLimits reached: {}",
        human::profile_name(catalog, &result.profile_id),
        human::clean(&result.operation_id),
        result.stats.entries_examined,
        result.stats.candidates_inspected,
        human::format_bytes(result.stats.hash_bytes),
        result.candidates.len(),
        result.stats.symlinks_skipped,
        result.stats.issues.len(),
        result.stats.issues_omitted,
        result.stats.limits_reached.len(),
    );
    for candidate in &result.candidates {
        output.push_str(&format!(
            "\nCandidate: {}\nReusable without additional approval: {}",
            human::clean(&candidate.inspection.path.display().to_string()),
            if candidate.automatically_reusable {
                "Yes"
            } else {
                "No"
            }
        ));
        if let Some(record) = &candidate.inspection.record {
            output.push_str(&format!(
                "\nObserved SHA-256: {}",
                human::clean(&record.sha256)
            ));
        }
    }
    if let Some(selected) = &result.selected {
        output.push_str(&format!(
            "\nSelected registration:\n{}",
            human::source_record(selected, catalog)
        ));
    } else {
        output.push_str("\nNo registration was selected. Next step: Review one candidate with portcove source inbox import PROFILE_ID PATH; apply only the exact plan returned by that review.");
    }
    output
}

pub(crate) fn external_removed(record: &ExternalRuntimeRecord, catalog: &Catalog) -> String {
    format!(
        "Stopped using this external installation for {}.\nFormer location: {}\nThe external files remain in place.\nNext step: Use portcove status PORT_ID to inspect current launch readiness.",
        human::port_name(catalog, &record.port_id),
        human::clean(&record.path.display().to_string())
    )
}

pub(crate) fn ghostship_recovery(result: &GhostshipRecoveryResult, catalog: &Catalog) -> String {
    format!(
        "Legacy data recovery completed\n{}\nRestored backup: {}\nSafety backup: {}\nRetained runtime data: {}",
        human::install_result(&result.install, catalog),
        human::clean(&result.restored_backup.id),
        human::clean(&result.safety_backup.id),
        human::clean(&result.runtime_safety_path.display().to_string())
    )
}

pub(crate) fn preparation_cleaned(result: &PreparationCleanupPreview) -> String {
    format!(
        "Retained preparation files discarded\nActivity: {}\nRemoved private folder: {}\nReviewed SHA-256: {}\nThe original installation and registered game files remain at their existing locations.",
        human::clean(&result.operation_id),
        human::clean(&result.retained_path.display().to_string()),
        human::clean(&result.preview_sha256)
    )
}

fn artwork_asset(asset: &portcove_core::LocalArtworkAsset) -> String {
    format!(
        "Image: {}\nSHA-256: {}\nSize: {} ({} × {} pixels)\nCreated: {}",
        human::clean(&asset.original_name),
        human::clean(&asset.sha256),
        human::format_bytes(asset.byte_size),
        asset.width,
        asset.height,
        human::utc_time(asset.imported_at)
    )
}

pub(crate) fn artwork_state(state: &portcove_core::ArtworkState, catalog: &Catalog) -> String {
    use portcove_core::{ArtworkAvailability, ArtworkResolvedSource, ArtworkSlot};
    let slot = match state.choice.slot {
        ArtworkSlot::Cover => "Cover",
        ArtworkSlot::Detail => "Detail image",
        ArtworkSlot::Landscape => "Landscape image",
        ArtworkSlot::Logo => "Logo",
    };
    let availability = match state.availability {
        ArtworkAvailability::Fallback => "Generated fallback",
        ArtworkAvailability::Available => "Available",
        ArtworkAvailability::Unavailable => "Selected image unavailable",
    };
    let source = match state.resolved_source {
        ArtworkResolvedSource::LocalImport { .. } => "Local import",
        ArtworkResolvedSource::IgdbCover { .. } | ArtworkResolvedSource::CatalogMedia { .. } => {
            "Catalog artwork"
        }
        ArtworkResolvedSource::GeneratedFallback => "Generated fallback",
    };
    let mut output = format!(
        "Artwork for {}\nRole: {slot}\nAvailability: {availability}\nSource: {source}\nChoice revision: {}",
        human::port_name(catalog, &state.choice.port_id),
        state.choice.revision
    );
    if state.choice.suppressed {
        output.push_str(if state.selection.is_some() {
            "\nArtwork hidden. Use artwork unhide to show the kept selection again, or artwork reset to return to automatic artwork."
        } else {
            "\nArtwork hidden. Use artwork unhide or artwork reset to return to automatic artwork."
        });
    }
    if let Some(asset) = &state.selection {
        output.push_str(&format!("\n{}", artwork_asset(asset)));
    }
    if let Some(credits) = artwork_credits(&state.attribution) {
        output.push_str(&format!("\n{credits}"));
    }
    if let Some(reason) = &state.reason {
        output.push_str(&format!(
            "\nReason: {}",
            human::clean(&portcove_core::redact_diagnostic_text(reason))
        ));
    }
    output
}

/// Provider credits stay with the image wherever it is shown.
pub(crate) fn artwork_credits(attribution: &[portcove_core::ArtworkAttribution]) -> Option<String> {
    if attribution.is_empty() {
        return None;
    }
    Some(
        attribution
            .iter()
            .map(|credit| {
                let provider = match credit.provider {
                    portcove_core::ArtworkProvider::Steamgriddb => "SteamGridDB",
                };
                format!(
                    "Image by {} on {provider} (image {})",
                    human::clean(&credit.author_name),
                    credit.asset_id
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

pub(crate) fn artwork_handoff(
    handoff: &portcove_core::DestinationArtworkHandoff,
    catalog: &Catalog,
) -> String {
    use portcove_core::{
        DestinationArtworkContent, DestinationArtworkRole, DestinationArtworkSource,
        DestinationArtworkUnavailableReason,
    };
    let role = match handoff.role {
        DestinationArtworkRole::PortraitCover => "Portrait cover",
        DestinationArtworkRole::LandscapeCover => "Landscape cover",
        DestinationArtworkRole::HeroBanner => "Hero banner",
    };
    let source = match handoff.source {
        DestinationArtworkSource::LocalImport { .. } => "Local import",
        DestinationArtworkSource::CatalogDefault { .. } => "Catalog default",
        DestinationArtworkSource::GeneratedFallback => "Generated fallback",
        DestinationArtworkSource::UnassignedRole => "Role not assigned",
    };
    let mut output = format!(
        "Artwork handoff for {}\nRole: {role}\nSource: {source}\nLibrary identity: {}",
        human::port_name(catalog, &handoff.port_id),
        human::clean(&handoff.library.id)
    );
    if let Some(choice) = &handoff.choice {
        output.push_str(&format!("\nChoice revision: {}", choice.revision));
    }
    match &handoff.content {
        DestinationArtworkContent::Available { asset } => output.push_str(&format!(
            "\nLocal original available\n{}",
            artwork_asset(asset)
        )),
        DestinationArtworkContent::Unavailable { reason } => output.push_str(match reason {
            DestinationArtworkUnavailableReason::RoleNotProvided => {
                "\nThis artwork role is not provided."
            }
            DestinationArtworkUnavailableReason::NoLocalOriginal => {
                "\nNo local original is available for this selection."
            }
            DestinationArtworkUnavailableReason::SelectedOriginalUnavailable => {
                "\nThe selected local original is unavailable."
            }
            DestinationArtworkUnavailableReason::SelectedImageNotWide => match handoff.role {
                DestinationArtworkRole::LandscapeCover => {
                    "\nThe selected landscape image is not displayed wider than tall, so it is not offered as a wide role."
                }
                _ => {
                    "\nThe selected detail image is not displayed wider than tall, so it is not offered as a wide role."
                }
            },
        }),
    }
    if let Some(credits) = artwork_credits(&handoff.attribution) {
        output.push_str(&format!("\n{credits}"));
    }
    output.push_str("\nThis observation does not grant destination ownership, copyright permission, or consent to write there.");
    output
}

pub(crate) fn artwork_bytes(
    result: &portcove_core::DestinationArtworkBytes,
    catalog: &Catalog,
) -> String {
    format!(
        "{}\nOriginal bytes returned: {}\nUse --json or --jsonl to receive the exact original byte array.",
        artwork_handoff(&result.handoff, catalog),
        human::format_bytes(result.original.len() as u64)
    )
}

pub(crate) fn unused_artwork(assets: &[portcove_core::LocalArtworkAsset]) -> String {
    if assets.is_empty() {
        return "No unreferenced local artwork images.".into();
    }
    format!(
        "Unreferenced local artwork: {} images\n\n{}\nNext step: Review an image's full SHA-256 before using artwork remove-unused.",
        assets.len(),
        assets
            .iter()
            .map(artwork_asset)
            .collect::<Vec<_>>()
            .join("\n\n")
    )
}

pub(crate) fn launch_record(
    view: Option<&LaunchSessionView>,
    request_id: &str,
    catalog: Option<&Catalog>,
    technical: bool,
) -> String {
    let Some(LaunchSessionView {
        record,
        exit_explanation,
        runtime_prerequisites: runtime_report,
    }) = view
    else {
        return format!(
            "No launch request was found for {}. No game was started by this read.\nNext step: Check the request ID and use the same --library as the original launch.",
            human::clean(request_id)
        );
    };
    let known_catalog = catalog.filter(|catalog| catalog.port(&record.port_id).is_ok());
    let target = known_catalog.map_or_else(
        || "Recorded port; current catalog name unavailable".to_owned(),
        |catalog| human::port_name(catalog, &record.port_id),
    );
    let phase = match record.phase {
        LaunchSessionPhase::Preparing => "Preparing launch",
        LaunchSessionPhase::Spawning => "Starting game process",
        LaunchSessionPhase::Running => "Game process running",
        LaunchSessionPhase::Collecting => "Collecting saves and settings",
        LaunchSessionPhase::Recovering => "Recovering launch state",
    };
    let outcome = match record.outcome {
        Some(LaunchSessionOutcome::Succeeded) => "Succeeded",
        Some(LaunchSessionOutcome::Failed) => "Failed",
        Some(LaunchSessionOutcome::Cancelled) => "Cancelled",
        None => "No terminal outcome recorded",
    };
    let mut output = format!(
        "Launch request: {}\nGame: {target}\nInstallation: {}\nPhase: {phase}\nOutcome: {outcome}\nStarted: {}\nLast recorded update: {}",
        human::clean(&record.id),
        human::clean(&record.install_id),
        human::utc_time(record.started_at),
        human::utc_time(record.updated_at)
    );
    if let Some(finished) = record.finished_at {
        output.push_str(&format!("\nFinished: {}", human::utc_time(finished)));
    }
    if let Some(exit_code) = record.exit_code {
        output.push_str(&format!("\nGame exit code: {exit_code}"));
    }
    if let Some(explained) = exit_explanation {
        output.push_str(&format!(
            "\nWhat likely happened: {}\nNext step: {}",
            explained.explanation, explained.next_action
        ));
    }
    if let Some(report) = runtime_report
        && report.missing().next().is_some()
    {
        output.push('\n');
        output.push_str(&runtime_prerequisites(Some(report)));
    }
    if technical && known_catalog.is_none() {
        output.push_str(&format!(
            "\nRecorded port ID (redacted): {}",
            human::clean(&portcove_core::redact_diagnostic_text(&record.port_id))
        ));
    }
    if let Some(message) = &record.message {
        if technical {
            output.push_str(&format!(
                "\nTechnical details (redacted): {}",
                human::clean(&portcove_core::redact_diagnostic_text(message))
            ));
        } else {
            output.push_str("\nUse --technical-details to include redacted recorded details.");
        }
    }
    output
}

fn runtime_name(requirement: &portcove_core::RuntimePrerequisite) -> String {
    let name = match requirement.runtime {
        WindowsRuntime::VisualCpp2015OrLater => {
            "Microsoft Visual C++ Redistributable (2015 or later)".to_owned()
        }
        WindowsRuntime::VisualCpp2013 => "Microsoft Visual C++ 2013 Redistributable".to_owned(),
        WindowsRuntime::VisualCpp2012 => "Microsoft Visual C++ 2012 Redistributable".to_owned(),
        WindowsRuntime::VisualCpp2010 => "Microsoft Visual C++ 2010 Redistributable".to_owned(),
        WindowsRuntime::DirectxJune2010 => "DirectX End-User Runtime (June 2010)".to_owned(),
        WindowsRuntime::Dotnet => {
            let framework = requirement.framework.as_ref();
            let product = match framework.map(|framework| framework.name.as_str()) {
                Some("Microsoft.WindowsDesktop.App") => ".NET Desktop Runtime".to_owned(),
                Some("Microsoft.AspNetCore.App") => "ASP.NET Core Runtime".to_owned(),
                Some("Microsoft.NETCore.App") => ".NET Runtime".to_owned(),
                Some(other) => format!(".NET shared framework {}", human::clean(other)),
                None => ".NET".to_owned(),
            };
            match framework {
                Some(framework) => format!("{product} {}", human::clean(&framework.version)),
                None => product,
            }
        }
    };
    match requirement.architecture {
        Some(portcove_core::WindowsArchitecture::X86) => format!("{name}, x86"),
        Some(portcove_core::WindowsArchitecture::X64) => format!("{name}, x64"),
        Some(portcove_core::WindowsArchitecture::Arm64) => format!("{name}, ARM64"),
        None => name,
    }
}

/// Microsoft runtimes an installed game's program uses. Only a runtime this
/// Windows host reports absent is called missing.
pub(crate) fn runtime_prerequisites(report: Option<&RuntimePrerequisiteReport>) -> String {
    let Some(report) = report else {
        return "This game has no installation or registered program to check.".to_owned();
    };
    match report.inspection {
        RuntimeInspection::NotWindowsProgram => {
            return "The game's program isn't a Windows program, so it doesn't use Microsoft's Windows runtimes.".to_owned();
        }
        RuntimeInspection::Unreadable => {
            return "Portcove couldn't read the game's program, so it can't tell which Microsoft runtimes it needs.".to_owned();
        }
        RuntimeInspection::Complete | RuntimeInspection::Partial => {}
    }
    let mut output = if report.requirements.is_empty() {
        "The game's program doesn't use any Microsoft runtime Portcove checks for.".to_owned()
    } else {
        let mut output = "Microsoft runtimes the game's program uses:".to_owned();
        for requirement in &report.requirements {
            let state = match requirement.presence {
                RuntimePresence::Present => "installed",
                RuntimePresence::Missing => "most likely missing",
                RuntimePresence::Unknown => "couldn't check",
            };
            output.push_str(&format!("\n- {}: {state}", runtime_name(requirement)));
            if requirement.presence == RuntimePresence::Missing {
                output.push_str(&format!(
                    "\n  Download from Microsoft: {}",
                    human::clean(&requirement.download_page)
                ));
            }
        }
        output
    };
    if report.inspection == RuntimeInspection::Partial {
        output.push_str(
            "\nPortcove couldn't read all of the game's files, so this list may be incomplete.",
        );
    }
    if report.host == portcove_core::RuntimeHostCheck::NotWindows && !report.requirements.is_empty()
    {
        output.push_str("\nPortcove checks whether these runtimes are installed only on Windows.");
    }
    if report.missing().next().is_some() {
        output.push_str(
            "\nNext step: Install the missing runtime from Microsoft's page, then start the game again.",
        );
    }
    output
}

/// The runtime report an install or update review carries for the package it
/// would activate. Nothing is said when nothing is needed or everything needed
/// is installed; an incomplete or unanswered check is never called "nothing
/// needed". Information only: it never changes what the review allows.
pub(crate) fn review_runtime_prerequisites(report: &RuntimePrerequisiteReport) -> Option<String> {
    let undetermined = matches!(
        report.inspection,
        RuntimeInspection::Partial | RuntimeInspection::Unreadable
    ) || report
        .requirements
        .iter()
        .any(|requirement| requirement.presence == RuntimePresence::Unknown);
    let mut missing = report.missing().peekable();
    if missing.peek().is_none() {
        return undetermined.then(|| {
            "Microsoft runtimes: Portcove couldn't confirm which ones this version needs, or whether this computer has them.\nYou can still continue. After this version is in use, `installation runtimes` checks again and names any runtime Portcove finds missing.".to_owned()
        });
    }
    let mut output = "Microsoft runtimes: This version most likely needs something from Microsoft that this computer doesn't have:".to_owned();
    for requirement in missing {
        output.push_str(&format!(
            "\n- {}\n  Download from Microsoft: {}",
            runtime_name(requirement),
            human::clean(&requirement.download_page)
        ));
    }
    if undetermined {
        output.push_str("\nPortcove couldn't check everything, so this list may be incomplete.");
    }
    output
        .push_str("\nYou can still continue. Get the listed items from Microsoft before you play.");
    Some(output)
}

/// Adapt a small, closed set of CLI-owned usage messages without changing the
/// Core failure report used by JSON, JSONL, retained activity, or exit mapping.
pub(crate) fn error(command: &str, error: &PortcoveError, technical: bool) -> String {
    let special = match (error.code, error.message.as_str()) {
        (ErrorCode::Usage, "operation cancelled") => Some((
            "Operation cancelled.",
            "The requested action was not confirmed.",
            true,
        )),
        (ErrorCode::Conflict, "GitHub login was cancelled before authorization completed") => {
            Some((
                "GitHub sign-in was cancelled before it finished.",
                "Run portcove auth login to start again.",
                true,
            ))
        }
        (ErrorCode::Usage, "provide PROFILE_ID or --all") => Some((
            "Provide PROFILE_ID or pass --all.",
            "Use portcove source list to find registered profile IDs, then repeat source verify with one ID or --all.",
            false,
        )),
        (ErrorCode::Usage, "provide PORT_ID or --all") => Some((
            "Provide PORT_ID or pass --all.",
            "Use portcove status to find installed ports, then repeat the command with one ID or --all.",
            false,
        )),
        (ErrorCode::Usage, "confirmation required; pass --yes") => Some((
            "Confirmation is required; pass --yes to continue.",
            "Review the selected action, then repeat it with --yes.",
            false,
        )),
        (
            ErrorCode::Usage,
            "auth set-token requires --stdin under --non-interactive; environment tokens are also supported",
        ) => Some((
            "With --non-interactive, auth set-token requires --stdin.",
            "Supply the token through standard input. You can also set PORTCOVE_GITHUB_TOKEN for this environment.",
            false,
        )),
        (
            ErrorCode::Usage,
            "artwork steamgriddb set-key requires --stdin under --non-interactive",
        ) => Some((
            "With --non-interactive, artwork steamgriddb set-key requires --stdin.",
            "Supply your SteamGridDB API key through standard input, or run the command without --non-interactive to enter it at a prompt.",
            false,
        )),
        (ErrorCode::Usage, "applying an import requires --expected-plan") => Some((
            "This restore requires the plan returned by its preview.",
            "Repeat library import without --apply, review the destination and payload, then pass that --expected-plan value with --apply.",
            false,
        )),
        (ErrorCode::Usage, "applying a move requires --expected-plan") => Some((
            "This move requires the plan returned by its preview.",
            "Repeat library move without --apply, review both locations, then pass that --expected-plan value with --apply.",
            false,
        )),
        (ErrorCode::Usage, "--apply requires --expected-plan") => Some((
            "Apply requires the exact plan returned by the preview.",
            "Repeat this command without --apply, review the current plan, then supply its --expected-plan value.",
            false,
        )),
        _ => None,
    };
    if let Some((summary, next, neutral)) = special {
        let mut report = error.report();
        report.presentation.summary = summary.into();
        if neutral {
            report.presentation.tone = portcove_core::FailureTone::Neutral;
        }
        let mut output = human::failure(&report, technical);
        output.push_str(&format!("\nNext step: {next}"));
        return output;
    }
    let report = error.report();
    let mut output = human::failure(&report, technical);
    // Core's summary names the remedy; the CLI adds its command form.
    if matches!(
        report.presentation.presentation_key.as_str(),
        "exact_release_channel_differs"
            | "exact_release_unreadable"
            | "exact_release_channel_changed"
    ) && let Some(port_id) = error.details.get("port_id").filter(|id| {
        !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    }) {
        output.push_str(&format!(
            "\nTo follow the channel again: portcove channel follow {port_id}"
        ));
    }
    if error.code == ErrorCode::Usage {
        // The command comes only from this adapter's fixed command-name map.
        let help = match command {
            "remove.preview" => "remove-preview".into(),
            "library.resume_import" => "library resume-import".into(),
            "library.abort_import" => "library abort-import".into(),
            "library.resume_move" => "library resume-move".into(),
            "library.abort_move" => "library abort-move".into(),
            "parse" | "startup" => String::new(),
            _ => command.split('.').collect::<Vec<_>>().join(" "),
        };
        let command = if help.is_empty() {
            "portcove".into()
        } else {
            format!("portcove {help}")
        };
        let label = if output.contains("Next step:") {
            "Command help"
        } else {
            "Next step"
        };
        output.push_str(&format!(
            "\n{label}: Run {command} --help to review the accepted arguments."
        ));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use portcove_core::LaunchSessionRecord;

    fn view(record: &LaunchSessionRecord) -> LaunchSessionView {
        LaunchSessionView::new(record.clone())
    }

    fn runtime_report(value: serde_json::Value) -> RuntimePrerequisiteReport {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn runtime_prerequisites_name_only_reported_absences_as_missing() {
        let report = runtime_report(serde_json::json!({
            "inspection": "complete", "host": "checked", "requirements": [
                {"runtime": "visual_cpp_2015_or_later", "architecture": "x64", "presence": "present",
                 "files": ["vcruntime140.dll"], "download_page": portcove_core::VISUAL_CPP_DOWNLOAD_PAGE},
                {"runtime": "directx_june_2010", "architecture": "x86", "presence": "missing",
                 "files": ["d3dx9_43.dll"], "missing_files": ["d3dx9_43.dll"],
                 "download_page": portcove_core::DIRECTX_DOWNLOAD_PAGE},
                {"runtime": "dotnet", "architecture": "x64", "presence": "unknown",
                 "framework": {"name": "Microsoft.WindowsDesktop.App", "version": "8.0.0"},
                 "download_page": "https://dotnet.microsoft.com/download/dotnet/8.0"}
            ]
        }));
        let text = runtime_prerequisites(Some(&report));
        assert!(
            text.contains("Microsoft Visual C++ Redistributable (2015 or later), x64: installed")
        );
        assert!(text.contains("DirectX End-User Runtime (June 2010), x86: most likely missing"));
        assert!(text.contains(&format!(
            "Download from Microsoft: {}",
            portcove_core::DIRECTX_DOWNLOAD_PAGE
        )));
        assert!(text.contains(".NET Desktop Runtime 8.0.0, x64: couldn't check"));
        assert!(text.contains("Next step: Install the missing runtime"));

        let unknown = runtime_report(serde_json::json!({
            "inspection": "partial", "host": "not_windows", "requirements": [
                {"runtime": "directx_june_2010", "architecture": "x64", "presence": "unknown",
                 "files": ["xinput1_3.dll"], "download_page": portcove_core::DIRECTX_DOWNLOAD_PAGE}
            ]
        }));
        let text = runtime_prerequisites(Some(&unknown));
        assert!(!text.contains("missing"), "{text}");
        assert!(text.contains("only on Windows"));
        assert!(text.contains("may be incomplete"));

        let mut failed: LaunchSessionRecord = serde_json::from_value(serde_json::json!({
            "id": "r", "port_id": "unknown", "install_id": "i", "install_root": "/i",
            "supervisor_pid": 1, "phase": "running", "started_at": 0, "updated_at": 1,
            "outcome": "failed", "exit_code": -1073741515,
        }))
        .unwrap();
        let mut explained = view(&failed);
        explained.runtime_prerequisites = Some(report);
        let text = launch_record(Some(&explained), "r", None, false);
        assert!(
            text.contains("DirectX End-User Runtime (June 2010), x86: most likely missing"),
            "{text}"
        );
        assert!(
            text.contains(portcove_core::DIRECTX_DOWNLOAD_PAGE),
            "{text}"
        );
        explained.runtime_prerequisites = Some(unknown);
        assert!(!launch_record(Some(&explained), "r", None, false).contains("Microsoft runtimes"));
        failed.exit_code = Some(3);
        assert!(
            !launch_record(Some(&view(&failed)), "r", None, false).contains("Microsoft runtimes")
        );
    }

    #[test]
    fn review_runtime_notes_name_missing_runtimes_and_never_call_unknown_nothing_needed() {
        let vc = |presence: &str| {
            serde_json::json!({"runtime": "visual_cpp_2015_or_later", "architecture": "x64",
                "presence": presence, "files": ["vcruntime140.dll"],
                "download_page": "https://aka.ms/vc14/vc_redist.x64.exe"})
        };
        let directx = serde_json::json!({"runtime": "directx_june_2010", "architecture": "x86",
            "presence": "missing", "files": ["d3dx9_43.dll"], "missing_files": ["d3dx9_43.dll"],
            "download_page": portcove_core::DIRECTX_DOWNLOAD_PAGE});
        let review = |inspection: &str, requirements: Vec<serde_json::Value>| {
            review_runtime_prerequisites(&runtime_report(serde_json::json!({
                "inspection": inspection, "host": "checked", "requirements": requirements
            })))
        };
        // Nothing needed, or everything needed installed: nothing to say.
        assert_eq!(review("complete", vec![]), None);
        assert_eq!(review("complete", vec![vc("present")]), None);

        let one = review("complete", vec![vc("missing")]).unwrap();
        assert_eq!(
            one,
            "Microsoft runtimes: This version most likely needs something from Microsoft that this computer doesn't have:\n\
             - Microsoft Visual C++ Redistributable (2015 or later), x64\n  \
             Download from Microsoft: https://aka.ms/vc14/vc_redist.x64.exe\n\
             You can still continue. Get the listed items from Microsoft before you play."
        );
        let several = review("complete", vec![vc("missing"), directx.clone()]).unwrap();
        assert!(several.contains("DirectX End-User Runtime (June 2010), x86"));
        assert!(several.contains(portcove_core::DIRECTX_DOWNLOAD_PAGE));
        assert!(!several.contains("incomplete"));

        let partial = review("partial", vec![directx]).unwrap();
        assert!(partial.contains("this list may be incomplete"), "{partial}");
        let undetermined = "Microsoft runtimes: Portcove couldn't confirm which ones this version needs, or whether this computer has them.\nYou can still continue. After this version is in use, `installation runtimes` checks again and names any runtime Portcove finds missing.";
        for unknown in [
            review("partial", vec![]),
            review("unreadable", vec![]),
            review("complete", vec![vc("unknown")]),
        ] {
            assert_eq!(unknown.as_deref(), Some(undetermined));
        }
    }

    #[test]
    fn install_plans_show_the_review_runtime_note_only_when_reported() {
        let mut plan: portcove_core::InstallPlan = serde_json::from_value(serde_json::json!({
            "port_id": "fixture", "channel": "stable", "platform": "windows-x86-64",
            "release": {"version": "v2", "channel": "stable", "published_at": null,
                "asset": {"name": "game.zip", "url": "https://example.invalid/game.zip",
                    "size": 4, "sha256": "a".repeat(64)}},
            "bundled_runtime": null, "download_bytes": 0, "action": "use_staged",
            "source_requirements": [],
            "storage": {"library_root": "owned", "volume_total_bytes": 1024,
                "volume_available_bytes": 1024},
            "output_location": {"port_id": "fixture", "library_root": "owned",
                "default_output_directory": "owned/ports", "configured_output_directory": null,
                "effective_output_directory": "owned/ports", "selection_source": "library_default",
                "user_data_root": "owned/user"}
        }))
        .unwrap();
        let catalog = portcove_core::Catalog::embedded().unwrap();
        assert!(!human::plan(&plan, &catalog).contains("Microsoft runtimes"));
        plan.runtime_prerequisites = Some(runtime_report(serde_json::json!({
            "inspection": "complete", "host": "checked", "requirements": [
                {"runtime": "visual_cpp_2015_or_later", "architecture": "x64", "presence": "missing",
                 "files": ["vcruntime140.dll"], "missing_files": ["vcruntime140.dll"],
                 "download_page": "https://aka.ms/vc14/vc_redist.x64.exe"}]
        })));
        let text = human::plan(&plan, &catalog);
        assert!(
            text.ends_with(
                "You can still continue. Get the listed items from Microsoft before you play."
            ),
            "{text}"
        );
        assert!(text.contains("Download from Microsoft: https://aka.ms/vc14/vc_redist.x64.exe"));
    }

    #[test]
    fn launch_readback_explains_failed_exit_codes_without_inventing_causes() {
        let mut record: LaunchSessionRecord = serde_json::from_value(serde_json::json!({
            "id": "r", "port_id": "unknown", "install_id": "i", "install_root": "/i",
            "supervisor_pid": 1, "phase": "running", "started_at": 0, "updated_at": 1,
            "outcome": "failed", "exit_code": -1073741515,
        }))
        .unwrap();
        let text = launch_record(Some(&view(&record)), "r", None, false);
        assert!(text.contains("What likely happened: A required DLL"));
        record.exit_code = Some(3);
        let text = launch_record(Some(&view(&record)), "r", None, false);
        assert!(text.contains("The game closed with an error."));
        record.outcome = Some(LaunchSessionOutcome::Cancelled);
        assert!(
            !launch_record(Some(&view(&record)), "r", None, false).contains("What likely happened")
        );
    }

    #[test]
    fn launch_readback_names_known_ports_and_keeps_unknown_targets_and_outcomes_honest() {
        let catalog = Catalog::embedded().unwrap();
        let port = &catalog.ports()[0];
        let mut record: LaunchSessionRecord = serde_json::from_value(serde_json::json!({
            "id": "owned-launch-request", "port_id": port.id, "install_id": "owned-install",
            "install_root": "/owned/installation", "supervisor_pid": 1,
            "phase": "running", "started_at": 0, "updated_at": 1,
        }))
        .unwrap();
        let original = serde_json::to_value(&record).unwrap();
        let running = launch_record(Some(&view(&record)), &record.id, Some(&catalog), false);
        assert!(running.contains(&format!("{} ({})", port.name, port.id)));
        assert!(running.contains("No terminal outcome recorded"));
        assert!(!running.contains("Game exit code:"));
        assert_eq!(serde_json::to_value(&record).unwrap(), original);
        for (outcome, label) in [
            (LaunchSessionOutcome::Succeeded, "Succeeded"),
            (LaunchSessionOutcome::Failed, "Failed"),
            (LaunchSessionOutcome::Cancelled, "Cancelled"),
        ] {
            record.outcome = Some(outcome);
            record.finished_at = Some(2);
            let before = serde_json::to_value(&record).unwrap();
            let text = launch_record(Some(&view(&record)), &record.id, Some(&catalog), false);
            assert!(text.contains(&format!("Outcome: {label}")), "{text}");
            assert!(text.contains("Finished: 1970-01-01T00:00:02Z"));
            assert_eq!(serde_json::to_value(&record).unwrap(), before);
        }
        record.port_id = "token=private-launch-target".into();
        record.message = Some("token=private-launch-message".into());
        for current_catalog in [Some(&catalog), None] {
            let text = launch_record(Some(&view(&record)), &record.id, current_catalog, false);
            assert!(text.contains("current catalog name unavailable"));
            assert!(!text.contains("private-launch"), "{text}");
            let details = launch_record(Some(&view(&record)), &record.id, current_catalog, true);
            assert!(details.contains("Recorded port ID (redacted):"));
            assert!(!details.contains("private-launch"), "{details}");
        }
    }

    #[test]
    fn hero_refusal_explains_the_displayed_shape_including_rotation() {
        use portcove_core::{
            ArtworkChoice, ArtworkSlot, DestinationArtworkContent, DestinationArtworkHandoff,
            DestinationArtworkRole, DestinationArtworkSource, DestinationArtworkUnavailableReason,
            LibraryIdentity,
        };
        let catalog = Catalog::embedded().unwrap();
        let port_id = catalog.ports()[0].id.clone();
        let handoff = DestinationArtworkHandoff {
            handoff_schema: portcove_core::ARTWORK_HANDOFF_SCHEMA,
            library: LibraryIdentity {
                id: "library".into(),
                root: "library".into(),
            },
            port_id: port_id.clone(),
            role: DestinationArtworkRole::HeroBanner,
            choice: Some(ArtworkChoice {
                port_id,
                slot: ArtworkSlot::Detail,
                revision: 1,
                asset_sha256: None,
                framing: None,
                suppressed: false,
            }),
            source: DestinationArtworkSource::UnassignedRole,
            selected_asset_sha256: None,
            content: DestinationArtworkContent::Unavailable {
                reason: DestinationArtworkUnavailableReason::SelectedImageNotWide,
            },
            attribution: Vec::new(),
        };
        let text = artwork_handoff(&handoff, &catalog);
        assert!(
            text.contains(
                "The selected detail image is not displayed wider than tall, so it is not offered as a wide role."
            ),
            "{text}"
        );
    }

    #[test]
    fn human_usage_guidance_preserves_machine_failure_and_committed_outcome() {
        let failure = PortcoveError::usage("confirmation required; pass --yes")
            .with_mutation_state(portcove_core::MutationState::Committed);
        let original = serde_json::to_value(failure.report()).unwrap();
        let text = error("remove", &failure, false);
        assert!(text.starts_with("Error: Confirmation is required; pass --yes to continue."));
        assert!(text.contains("The change was saved."));
        assert!(text.contains("Next step:"));
        assert_eq!(serde_json::to_value(failure.report()).unwrap(), original);
        assert_eq!(crate::exit_code(&failure), 2);
    }

    #[test]
    fn cancellation_is_neutral_without_reclassifying_its_machine_error() {
        for (command, failure, code) in [
            ("remove", PortcoveError::usage("operation cancelled"), 2),
            (
                "auth.login",
                PortcoveError::conflict(
                    "GitHub login was cancelled before authorization completed",
                ),
                14,
            ),
            (
                "install",
                PortcoveError::new(ErrorCode::Cancelled, "caller stopped the operation"),
                130,
            ),
        ] {
            let original = serde_json::to_value(failure.report()).unwrap();
            let text = error(command, &failure, false);
            assert!(!text.starts_with("Error:"), "{text}");
            assert!(text.contains("cancelled"), "{text}");
            assert_eq!(serde_json::to_value(failure.report()).unwrap(), original);
            assert_eq!(crate::exit_code(&failure), code);
        }
    }

    #[test]
    fn batch_failures_do_not_erase_successful_items_or_expose_raw_details() {
        let catalog = Catalog::embedded().unwrap();
        let id = catalog.ports()[0].id.clone();
        let outcomes = vec![
            PortBatchOutcome::success(id.clone(), 7_u32),
            PortBatchOutcome::failure(id, &PortcoveError::network("private-failure-canary")),
        ];
        let original = serde_json::to_value(&outcomes).unwrap();
        let text = port_batch(
            "Fixture results",
            &outcomes,
            &catalog,
            false,
            |result, _| format!("Committed item {result}"),
        );
        assert!(text.contains("2 ports; 1 succeeded, 1 did not succeed"));
        assert!(text.contains("Committed item 7"));
        assert!(!text.contains("private-failure-canary"));
        assert_eq!(serde_json::to_value(&outcomes).unwrap(), original);
        assert!(
            port_batch::<u32>(
                "Fixture results",
                &[],
                &catalog,
                false,
                |_, _| unreachable!()
            )
            .contains("no installed ports")
        );
    }

    #[test]
    fn deferred_update_checks_read_as_not_checked_in_json_and_text() {
        let catalog = Catalog::embedded().unwrap();
        let ids = catalog
            .ports()
            .iter()
            .take(3)
            .map(|port| port.id.clone())
            .collect::<Vec<_>>();
        // Core's own tests pin how a failure maps to its deferral; this pins how
        // the CLI serializes and words one.
        let deferred = |id: &String, resets_at, reset_reported| PortBatchOutcome {
            deferred: Some(portcove_core::UpdateCheckDeferral {
                resets_at: Some(resets_at),
                reset_reported,
            }),
            ..PortBatchOutcome::failure(id.clone(), &PortcoveError::network("private-limit-canary"))
        };
        let outcomes = vec![
            PortBatchOutcome::success(ids[0].clone(), 7_u32),
            deferred(&ids[1], 1_800_000_000, true),
            deferred(&ids[2], 1_800_000_600, false),
        ];
        let json = serde_json::to_value(&outcomes).unwrap();
        assert_eq!(
            json[0].get("deferred"),
            None,
            "a checked item has no deferral"
        );
        assert_eq!(
            json[1]["deferred"],
            serde_json::json!({"resets_at": 1_800_000_000, "reset_reported": true})
        );
        assert_eq!(
            json[2]["deferred"],
            serde_json::json!({"resets_at": 1_800_000_600, "reset_reported": false})
        );
        assert_eq!(json[1]["ok"], false);

        let text = port_batch("Update checks", &outcomes, &catalog, false, |result, _| {
            format!("Committed item {result}")
        });
        assert!(
            text.contains("3 ports; 1 succeeded, 0 did not succeed, 2 not checked"),
            "{text}"
        );
        let summary = text.lines().nth(1).unwrap();
        assert!(
            summary.ends_with(&format!(
                "Resets: about {} (estimated by Portcove).",
                crate::human::utc_time(1_800_000_600)
            )),
            "{summary}"
        );
        assert!(text.contains(&format!(
            "Not checked: request limit. Resets: {}.",
            crate::human::utc_time(1_800_000_000)
        )));
        assert!(!text.contains("private-limit-canary"));
        assert_eq!(serde_json::to_value(&outcomes).unwrap(), json);
    }

    #[test]
    fn auth_and_transfer_usage_errors_point_to_real_supported_routes() {
        let text = error(
            "auth.set-token",
            &PortcoveError::usage(
                "auth set-token requires --stdin under --non-interactive; environment tokens are also supported",
            ),
            false,
        );
        assert!(text.contains("--stdin") && text.contains("PORTCOVE_GITHUB_TOKEN"));
        let text = error(
            "library.import",
            &PortcoveError::usage("applying an import requires --expected-plan"),
            false,
        );
        assert!(text.contains("restore") && text.contains("without --apply"));
        for (command, route) in [
            ("library.resume_import", "library resume-import"),
            ("library.abort_import", "library abort-import"),
            ("library.resume_move", "library resume-move"),
            ("library.abort_move", "library abort-move"),
            ("remove.preview", "remove-preview"),
        ] {
            let failure = PortcoveError::usage("private-usage-detail-canary");
            let original = serde_json::to_value(failure.report()).unwrap();
            let text = error(command, &failure, false);
            assert!(text.contains(&format!("portcove {route} --help")), "{text}");
            assert!(
                text.contains("inspect portcove status and portcove activity"),
                "{text}"
            );
            assert!(
                text.contains("couldn't confirm whether anything changed"),
                "{text}"
            );
            assert!(!text.contains("private-usage-detail-canary"), "{text}");
            assert!(
                !text.contains("_import --help") && !text.contains("_move --help"),
                "{text}"
            );
            assert_eq!(serde_json::to_value(failure.report()).unwrap(), original);
            assert_eq!(crate::exit_code(&failure), 2);
        }
    }
}
