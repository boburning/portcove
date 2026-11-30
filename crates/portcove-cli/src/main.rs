use std::{
    io::{self, IsTerminal, Read, Write},
    process::ExitCode,
};

use clap::{Parser, error::ErrorKind};
use portcove_core::{
    API_SCHEMA_VERSION, ApplicationRuntimeGuard, BackupAction, CapabilityDocument,
    ChildProcessClass, ChildProcessPolicy, ErrorCode, GithubDeviceLogin, GithubDeviceLoginState,
    GithubReleaseProvider, HostPreferenceStore, IdentifiedLaunchRequest, InstallOverrides,
    LaunchSignal, LaunchStdio, OperationCoordinator, OperationEvent, PortcoveError,
    PortcoveService, Result, SourceImportMode, SourceVerification, UpdatePolicy,
    forward_launch_signal,
};
use schemars::JsonSchema;
use serde::Serialize;
use tracing_subscriber::{EnvFilter, Layer, layer::SubscriberExt};

#[cfg(test)]
use portcove_core::OperationEventKind;

mod args;
use args::*;

mod cancellation;
mod catalog;
mod startup;
use catalog::CatalogCommand;
mod game_settings;
mod human;
mod human_adapters;
mod installation_reclamation_human;
mod profile;
mod progress;
mod retained_build_human;
mod saves;
mod steamgriddb;
use progress::HumanProgress;
mod schema;
mod setup;

// Read-only consumers can identify a compatible standalone CLI without
// executing an arbitrary PATH candidate. Keep this marker versioned whenever
// the Steam `exec` handoff contract changes.
#[used]
static PORTCOVE_CLI_STEAM_EXEC_IDENTITY: &[u8] = concat!(
    "PORTCOVE_CLI_STEAM_EXEC_IDENTITY_V1|product=",
    env!("CARGO_PKG_VERSION"),
    "|capability=exec"
)
.as_bytes();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputMode {
    Human,
    Json,
    Jsonl,
}

#[derive(Debug, Serialize, JsonSchema)]
struct ApiResponse<T: JsonSchema> {
    schema_version: u32,
    ok: bool,
    command: String,
    data: Option<T>,
    error: Option<ApiError>,
}

type ApiError = portcove_core::FailureReport;

#[derive(Debug, Serialize, JsonSchema)]
struct AboutDocument {
    product: String,
    version: String,
    description: String,
    repository: String,
    license: String,
}

#[derive(Debug, Serialize, JsonSchema)]
struct PortBatchOutcome<T: JsonSchema> {
    port_id: String,
    ok: bool,
    result: Option<T>,
    error: Option<ApiError>,
    /// An update check a provider request limit stopped: not checked, update state
    /// unknown; the next check starts with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deferred: Option<portcove_core::UpdateCheckDeferral>,
}

impl<T: JsonSchema> PortBatchOutcome<T> {
    fn success(port_id: String, result: T) -> Self {
        Self {
            port_id,
            ok: true,
            result: Some(result),
            error: None,
            deferred: None,
        }
    }

    fn failure(port_id: String, error: &PortcoveError) -> Self {
        Self {
            port_id,
            ok: false,
            result: None,
            error: Some(api_error(error)),
            deferred: None,
        }
    }

    /// An update check failure, recording a request-limit deferral when it is one.
    fn check_failure(port_id: String, error: &PortcoveError) -> Self {
        Self {
            deferred: error.update_check_deferral(),
            ..Self::failure(port_id, error)
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
struct SourceBatchOutcome {
    profile_id: String,
    ok: bool,
    result: Option<SourceVerification>,
    error: Option<ApiError>,
}

const CLI_RUNTIME_STACK_BYTES: usize = 8 * 1024 * 1024;

fn main() -> ExitCode {
    portcove_diagnostics::install_panic_hook();
    std::hint::black_box(PORTCOVE_CLI_STEAM_EXEC_IDENTITY);
    let runtime = std::thread::Builder::new()
        .name("portcove-main".into())
        .stack_size(CLI_RUNTIME_STACK_BYTES)
        .spawn(run);
    match runtime {
        Ok(runtime) => match runtime.join() {
            Ok(exit) => exit,
            Err(panic) => std::panic::resume_unwind(panic),
        },
        Err(error) => {
            eprintln!("Portcove could not initialize its runtime thread: {error}");
            ExitCode::FAILURE
        }
    }
}

fn command_is_observation(command: &Commands) -> bool {
    crate::startup::startup_mode(command) == crate::startup::StartupMode::ReadOnly
}

#[tokio::main]
async fn run() -> ExitCode {
    let raw_args = std::env::args_os().collect::<Vec<_>>();
    #[cfg(windows)]
    if let [_, mode, library, session, supervisor] = raw_args.as_slice()
        && mode == portcove_core::LAUNCH_JOB_KEEPER_MODE
    {
        let (Some(session), Some(supervisor)) = (
            session.to_str(),
            supervisor
                .to_str()
                .and_then(|value| value.parse::<u32>().ok()),
        ) else {
            return ExitCode::FAILURE;
        };
        let result = (|| {
            let _runtime = ApplicationRuntimeGuard::acquire(
                &HostPreferenceStore::application_runtime_lock_path()?,
            )?;
            let library = portcove_core::Library::open(std::path::PathBuf::from(library))?;
            portcove_core::run_launch_job_keeper(library, session, supervisor)
        })();
        return if result.is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    let requested_mode = requested_output_mode(&raw_args);
    // Parsing is in-memory only. Start the host session before handling its
    // result or opening preferences, the runtime lease, or any library.
    let parsed = Cli::try_parse_from(raw_args);
    let verbosity = parsed.as_ref().map_or(0, |cli| cli.verbose);
    let (host, mut diagnostic_guard) = portcove_diagnostics::HostDiagnostics::start(
        portcove_diagnostics::Surface::Cli,
        portcove_diagnostics::debug_requested() || verbosity >= 2,
    );
    // Retain the existing stderr verbosity contract. The new host lifecycle
    // observations are file-only, so they do not enter machine or game streams.
    let subscriber = tracing_subscriber::registry()
        .with(host.layer().with_filter(host.filter()))
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(io::stderr)
                .with_filter(stderr_diagnostic_filter(verbosity)),
        );
    // A subscriber or file-sink failure cannot change the command's outcome.
    let _ = tracing::subscriber::set_global_default(subscriber);
    tracing::debug!(
        target: "portcove_cli::host_diagnostics",
        component = "startup",
        phase = "start",
        message = "CLI diagnostic debug enabled"
    );
    let exit = run_parsed(parsed, requested_mode).await;
    if let Some(guard) = diagnostic_guard.as_mut() {
        let _ = guard.shutdown(std::time::Duration::from_secs(2));
    }
    exit
}

fn stderr_diagnostic_filter(verbosity: u8) -> EnvFilter {
    let level = match verbosity {
        0 => "warn",
        1 => "info",
        _ => "debug",
    };
    EnvFilter::new(format!(
        "{level},portcove_cli::host_diagnostics=off,portcove_core::host_diagnostics=off"
    ))
}

async fn run_parsed(
    parsed: std::result::Result<Cli, clap::Error>,
    requested_mode: OutputMode,
) -> ExitCode {
    let cli = match parsed {
        Ok(cli) => cli,
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) =>
        {
            let exit_code = error.exit_code().try_into().unwrap_or(2);
            let _ = error.print();
            return ExitCode::from(exit_code);
        }
        Err(error) if requested_mode != OutputMode::Human => {
            startup::record_diagnostic(
                startup::DiagnosticPhase::Arguments,
                false,
                Some(ErrorCode::Usage),
            );
            let error = PortcoveError::usage(error.to_string().trim());
            render_error(requested_mode, "cli", &error, false);
            return ExitCode::from(exit_code(&error));
        }
        Err(error) => {
            startup::record_diagnostic(
                startup::DiagnosticPhase::Arguments,
                false,
                Some(ErrorCode::Usage),
            );
            let exit_code = error.exit_code().try_into().unwrap_or(2);
            let _ = error.print();
            return ExitCode::from(exit_code);
        }
    };
    startup::record_diagnostic(startup::DiagnosticPhase::Arguments, true, None);
    let mode = if cli.json {
        OutputMode::Json
    } else if cli.jsonl {
        OutputMode::Jsonl
    } else {
        OutputMode::Human
    };
    let command_name = command_name(&cli.command).to_owned();
    let technical_details = cli.technical_details;
    match execute(cli, mode).await {
        Ok(exit) => {
            startup::record_diagnostic(
                startup::DiagnosticPhase::Command,
                exit == ExitCode::SUCCESS,
                None,
            );
            exit
        }
        Err(error) => {
            startup::record_diagnostic(startup::DiagnosticPhase::Command, false, Some(error.code));
            render_error(mode, &command_name, &error, technical_details);
            ExitCode::from(exit_code(&error))
        }
    }
}

fn requested_output_mode(args: &[std::ffi::OsString]) -> OutputMode {
    args.iter()
        .skip(1)
        .find_map(|argument| match argument.to_str() {
            Some("--json") => Some(OutputMode::Json),
            Some("--jsonl") => Some(OutputMode::Jsonl),
            _ => None,
        })
        .unwrap_or(OutputMode::Human)
}

#[cfg(feature = "qualification-fixtures")]
fn require_qualification_update_binding(cli: &Cli) -> Result<()> {
    if matches!(
        &cli.command,
        Commands::Installation {
            command: InstallationCommand::QualificationUpdatePlan { .. }
                | InstallationCommand::QualificationUpdateRun { .. }
        }
    ) && (cli.qualification_provider_origin.is_none()
        || cli.qualification_provider_library.is_none()
        || cli.library.is_none())
    {
        return Err(PortcoveError::usage(
            "qualification update requires an explicit provider and library binding",
        ));
    }
    Ok(())
}

#[cfg(feature = "qualification-fixtures")]
fn require_qualification_proxy_free_environment(
    cli: &Cli,
    environment: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> Result<()> {
    if cli.qualification_provider_origin.is_none() && cli.qualification_provider_library.is_none() {
        return Ok(());
    }
    if environment.into_iter().any(|(name, value)| {
        !value.is_empty()
            && name.to_str().is_some_and(|name| {
                ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"]
                    .iter()
                    .any(|proxy| name.eq_ignore_ascii_case(proxy))
            })
    }) {
        return Err(PortcoveError::usage(
            "qualification provider refuses proxy environment",
        ));
    }
    Ok(())
}

async fn execute(cli: Cli, mode: OutputMode) -> Result<ExitCode> {
    #[cfg(feature = "qualification-fixtures")]
    {
        execute_with_qualification_environment(cli, mode, std::env::vars_os()).await
    }
    #[cfg(not(feature = "qualification-fixtures"))]
    {
        execute_after_qualification_preflight(cli, mode).await
    }
}

#[cfg(feature = "qualification-fixtures")]
async fn execute_with_qualification_environment(
    cli: Cli,
    mode: OutputMode,
    environment: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> Result<ExitCode> {
    require_qualification_update_binding(&cli)?;
    require_qualification_proxy_free_environment(&cli, environment)?;
    execute_after_qualification_preflight(cli, mode).await
}

async fn execute_after_qualification_preflight(cli: Cli, mode: OutputMode) -> Result<ExitCode> {
    if let Commands::Catalog {
        command:
            CatalogCommand::InspectPackageShape {
                archive,
                port,
                platform,
                size,
                sha256,
                predecessor_observation,
            },
    } = &cli.command
    {
        let platform = serde_json::from_value(serde_json::Value::String(platform.clone()))
            .map_err(|_| portcove_core::PortcoveError::usage("unknown package platform"))?;
        let observation = predecessor_observation
            .as_deref()
            .map(|input| {
                if input.len() > 2048 {
                    return Err(portcove_core::PortcoveError::usage(
                        "package observation exceeds its size bound",
                    ));
                }
                serde_json::from_str::<portcove_core::PackageLayoutObservation>(input)
                    .map_err(|_| portcove_core::PortcoveError::usage("invalid package observation"))
            })
            .transpose()?;
        let catalog = portcove_core::Catalog::embedded()?;
        render_read_success(
            mode,
            "catalog.inspect-package-shape",
            portcove_core::inspect_package_shape_archive_observed(
                archive,
                catalog.port(port)?,
                platform,
                *size,
                sha256,
                observation.as_ref(),
            )?,
            |inspection| {
                format!(
                    "Package shape for {}: {} programs, {} configuration files; shadow verdict {}.",
                    inspection.port_id,
                    inspection.shape.programs.as_ref().map_or(0, Vec::len),
                    inspection.shape.config_files.as_ref().map_or(0, Vec::len),
                    shape_verdict_text(&inspection.verdict, inspection.provenance)
                )
            },
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Catalog {
        command: CatalogCommand::ClassifyListingNames { input },
    } = &cli.command
    {
        const MAXIMUM_INPUT_BYTES: u64 = 8 * 1024 * 1024;
        let file = std::fs::File::open(input)?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut std::io::Read::take(file, MAXIMUM_INPUT_BYTES + 1),
            &mut bytes,
        )?;
        if bytes.len() as u64 > MAXIMUM_INPUT_BYTES {
            return Err(portcove_core::PortcoveError::usage(
                "listing name classification input exceeds 8 MiB",
            ));
        }
        let names: portcove_core::ListingNamesInput = serde_json::from_slice(&bytes)
            .map_err(|_| portcove_core::PortcoveError::usage("invalid listing names input"))?;
        render_read_success(
            mode,
            "catalog.classify-listing-names",
            portcove_core::classify_listing_names(&names)?,
            |classification| {
                format!(
                    "Listing names: {} releases, {} assets, {} programs classified.",
                    classification.releases.len(),
                    classification.assets.len(),
                    classification.programs.len()
                )
            },
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Catalog {
        command:
            CatalogCommand::InspectListingArtifact {
                archive,
                platform,
                size,
                sha256,
            },
    } = &cli.command
    {
        let platform = serde_json::from_value(serde_json::Value::String(platform.clone()))
            .map_err(|_| portcove_core::PortcoveError::usage("unknown package platform"))?;
        render_read_success(
            mode,
            "catalog.inspect-listing-artifact",
            portcove_core::inspect_listing_artifact_archive(archive, platform, *size, sha256)?,
            |inspection| {
                format!(
                    "Listing artifact: {} files, {} player candidates.",
                    inspection.files,
                    inspection.player_candidates.len()
                )
            },
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Catalog {
        command:
            CatalogCommand::InspectPackageLayout {
                archive,
                platform,
                size,
                sha256,
                ignore_verified_macos_libraries,
                classify_linux_programs_by_format,
            },
    } = &cli.command
    {
        let platform = serde_json::from_value(serde_json::Value::String(platform.clone()))
            .map_err(|_| portcove_core::PortcoveError::usage("unknown package platform"))?;
        render_read_success(
            mode,
            "catalog.inspect-package-layout",
            portcove_core::inspect_package_archive_with_program_filter(
                archive,
                platform,
                *size,
                sha256,
                portcove_core::PackageProgramFilter {
                    ignore_verified_macos_libraries: *ignore_verified_macos_libraries,
                    classify_linux_programs_by_format: *classify_linux_programs_by_format,
                },
            )?,
            |layout| {
                format!(
                    "Observed {} directories and {} program paths.",
                    layout.directories.len(),
                    layout.executables.len()
                )
            },
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Catalog {
        command:
            CatalogCommand::InspectListings {
                path,
                format_version,
            },
    } = &cli.command
    {
        let file = std::fs::File::open(path)?;
        let mut bytes = String::new();
        // One byte past Core's bound lets Core report the refusal itself.
        file.take(portcove_core::MAX_LISTING_DIRECTORY_TEXT_BYTES as u64 + 1)
            .read_to_string(&mut bytes)?;
        let document = portcove_core::CatalogListingDocument::from_json(&bytes)?;
        let document = if let Some(version) = format_version {
            document.export_format(*version)?
        } else {
            document
        };
        render_read_success(mode, "catalog.inspect-listings", document, |document| {
            format!(
                "Validated {} descriptive listings.",
                document.listings.len()
            )
        })?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Catalog {
        command: CatalogCommand::CanonicalDefinitionProjection { file },
    } = &cli.command
    {
        render_read_success(
            mode,
            "catalog.canonical-definition-projection",
            portcove_core::canonical_definition_projection(file)?,
            String::clone,
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Catalog {
        command: CatalogCommand::InspectDefinitionPublication { directory },
    } = &cli.command
    {
        render_read_success(
            mode,
            catalog::DEFINITION_PUBLICATION_INSPECTION_COMMAND,
            portcove_core::inspect_definition_publication(directory)?,
            |report| catalog::publication_inspection(report, cli.technical_details),
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Catalog {
        command: CatalogCommand::InspectDefinitionDelivery,
    } = &cli.command
    {
        render_read_success(
            mode,
            "catalog.inspect-definition-delivery",
            portcove_core::inspect_official_definition_delivery().await,
            |report| {
                format!(
                    "Official definition delivery: {}; {} verified definitions.{}",
                    report.serving.as_str(),
                    report.definitions.len(),
                    report
                        .reason
                        .as_deref()
                        .map(|reason| format!(" {reason}"))
                        .unwrap_or_default()
                )
            },
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Catalog {
        command: CatalogCommand::InspectTargets { ports, platforms },
    } = &cli.command
    {
        let platforms = platforms
            .iter()
            .map(|platform| {
                serde_json::from_value::<portcove_core::Platform>(serde_json::Value::String(
                    platform.clone(),
                ))
                .map_err(|_| {
                    portcove_core::PortcoveError::usage(format!(
                        "unknown target platform: {platform}"
                    ))
                })
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        render_read_success(
            mode,
            "catalog.inspect-targets",
            portcove_core::inspect_targets(
                &portcove_core::Catalog::embedded()?,
                ports,
                &platforms,
            )?,
            |report| {
                let offered = report
                    .ports
                    .iter()
                    .flat_map(|port| &port.targets)
                    .filter(|target| target.routes.iter().any(|route| route.offered))
                    .count();
                format!(
                    "Inspected {} ports on {} platforms; {offered} port-platform pairs offer a route for a fresh library. Trust eligibility, installed state and readiness are not assessed.",
                    report.ports.len(),
                    report.platforms.len()
                )
            },
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Catalog {
        command:
            CatalogCommand::InspectProposal {
                file,
                repository_authoring,
            },
    } = &cli.command
    {
        render_read_success(
            mode,
            "catalog.inspect-proposal",
            if *repository_authoring {
                portcove_core::Catalog::inspect_repository_proposal(file)?
            } else {
                portcove_core::Catalog::inspect_proposal(file)?
            },
            |report| catalog::proposal_inspection(report, cli.technical_details),
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Catalog {
        command: CatalogCommand::InspectSettingsQualification { file },
    } = &cli.command
    {
        let mut bytes = Vec::new();
        std::fs::File::open(file)?
            .take(4 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        render_read_success(
            mode,
            "catalog.inspect-settings-qualification",
            portcove_core::inspect_game_settings_qualification(&bytes)?,
            |_| {
                "Settings document qualification passed; upstream and publication acceptance remain separate.".into()
            },
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    let preferences = startup::observe(
        startup::DiagnosticPhase::Preferences,
        host_preference_store(),
    )?;
    let _application_runtime = startup::observe(
        startup::DiagnosticPhase::RuntimeLease,
        HostPreferenceStore::application_runtime_lock_path()
            .and_then(|path| ApplicationRuntimeGuard::acquire(&path)),
    )?;
    if let Commands::Catalog {
        command: CatalogCommand::CheckCapabilities { file },
    } = &cli.command
    {
        let report = portcove_core::inspect_definition_capabilities(file)?;
        render_read_success(
            mode,
            "catalog.check-capabilities",
            report,
            catalog::definition_capabilities,
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    if matches!(&cli.command, Commands::About) {
        render_about(mode)?;
        return Ok(ExitCode::SUCCESS);
    }
    if matches!(&cli.command, Commands::Capabilities) {
        let mut capabilities = CapabilityDocument::current();
        capabilities.commands = registered_command_capabilities();
        render_read_success(mode, "capabilities", capabilities, human::capabilities)?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Schema {
        command: SchemaCommand::Export { contract },
    } = &cli.command
    {
        render_success(mode, "schema.export", schema::document(*contract))?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Catalog {
        command:
            CatalogCommand::InspectObservation {
                port_id,
                file,
                repository_id,
                provider_facts,
            },
    } = &cli.command
    {
        let catalog = portcove_core::Catalog::embedded()?;
        let port = catalog.port(port_id)?;
        if port.release.provider != portcove_core::ReleaseSource::Github {
            if !provider_facts || repository_id.is_some() {
                return Err(portcove_core::PortcoveError::verification(
                    "non-GitHub observation must not invent a GitHub repository identity",
                ));
            }
            let report = portcove_core::inspect_provider_observation(port, file)?;
            render_read_success(mode, "catalog.inspect-observation", report, |report| {
                serde_json::to_string_pretty(report).unwrap_or_default()
            })?;
            return Ok(ExitCode::SUCCESS);
        }
        if *provider_facts {
            return Err(portcove_core::PortcoveError::verification(
                "GitHub observations require their repository identity, not provider-facts mode",
            ));
        }
        let report = portcove_core::inspect_upstream_observation(
            port,
            repository_id.ok_or_else(|| {
                portcove_core::PortcoveError::verification(
                    "GitHub observation requires --repository-id",
                )
            })?,
            file,
        )?;
        render_read_success(mode, "catalog.inspect-observation", report, |report| {
            catalog::upstream_observation(
                report,
                catalog
                    .port(port_id)
                    .expect("port was resolved before inspection"),
            )
        })?;
        return Ok(ExitCode::SUCCESS);
    }
    let platform_default = startup::observe(
        startup::DiagnosticPhase::LibrarySelection,
        portcove_core::Library::default_root(),
    )?;
    if let Commands::Library { command } = &cli.command {
        execute_library(
            &preferences,
            cli.library.as_deref(),
            &platform_default,
            command,
            mode,
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Tool { command } = &cli.command {
        execute_tool(&preferences, command, mode)?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Commands::Dat { command } = &cli.command {
        execute_dat(&preferences, command, mode)?;
        return Ok(ExitCode::SUCCESS);
    }
    let selection = startup::observe(
        startup::DiagnosticPhase::LibrarySelection,
        preferences.resolve(cli.library.as_deref(), &platform_default),
    )?;
    let library = startup::observe(
        startup::DiagnosticPhase::LibraryOpen,
        if matches!(
            &cli.command,
            Commands::Catalog {
                command: CatalogCommand::PrepareSuccessorEvidence { .. },
            }
        ) {
            portcove_core::Library::open_current_for_observation(&selection.root)
        } else {
            portcove_core::Library::open(selection.root)
        },
    )?;
    if let Commands::Launch {
        command: LaunchCommand::Show { request_id },
    } = &cli.command
    {
        let record = library
            .launch_request(&request_id.to_string())?
            .map(|record| {
                portcove_core::LaunchSessionView::new(record).with_runtime_prerequisites(&library)
            });
        // Observation must remain available even when current catalog/provider
        // initialization fails. This optional human lookup never advances recovery.
        let display_service = if mode == OutputMode::Human {
            PortcoveService::new_read_only(library).ok()
        } else {
            None
        };
        render_read_success(mode, "launch.show", record, |record| {
            human_adapters::launch_record(
                record.as_ref(),
                &request_id.to_string(),
                display_service.as_ref().map(PortcoveService::catalog),
                cli.technical_details,
            )
        })?;
        return Ok(ExitCode::SUCCESS);
    }
    #[cfg(feature = "qualification-fixtures")]
    let qualification_provider = match (
        cli.qualification_provider_origin.as_deref(),
        cli.qualification_provider_library.as_deref(),
    ) {
        (Some(origin), Some(root)) => Some(std::sync::Arc::new(
            GithubReleaseProvider::for_qualification_library(&library, root, origin)?,
        )
            as std::sync::Arc<dyn portcove_core::ReleaseProvider>),
        (None, None) => None,
        _ => {
            return Err(PortcoveError::verification(
                "incomplete qualification provider binding",
            ));
        }
    };
    #[cfg(not(feature = "qualification-fixtures"))]
    let qualification_provider: Option<std::sync::Arc<dyn portcove_core::ReleaseProvider>> = None;
    let service = std::sync::Arc::new(startup::observe(
        startup::DiagnosticPhase::ServiceStartup,
        match qualification_provider {
            Some(provider) if command_is_observation(&cli.command) => {
                PortcoveService::with_provider_read_only(library, provider)
            }
            Some(provider) => PortcoveService::with_provider(library, provider),
            None if command_is_observation(&cli.command) => PortcoveService::new_read_only(library),
            None => PortcoveService::new(library),
        },
    )?);
    #[cfg(feature = "qualification-fixtures")]
    let qualification_update_run = matches!(
        &cli.command,
        Commands::Installation {
            command: InstallationCommand::QualificationUpdateRun { .. }
        }
    );
    #[cfg(not(feature = "qualification-fixtures"))]
    let qualification_update_run = false;
    let _cancellation_signals = (qualification_update_run
        || matches!(
            &cli.command,
            Commands::Install(_)
                | Commands::Installation {
                    command: InstallationCommand::Run { .. }
                        | InstallationCommand::ReferenceBind { .. }
                        | InstallationCommand::ReferenceRemove { .. }
                        | InstallationCommand::ReferenceRetire { .. }
                }
                | Commands::Update(_)
                | Commands::Ensure(_)
                | Commands::Reconcile(_)
                | Commands::Check(_)
                | Commands::Catalog {
                    command: CatalogCommand::Update { apply: true, .. }
                }
                | Commands::Source {
                    command: SourceCommand::Discover(_)
                }
                | Commands::Setup {
                    command: setup::SetupCommand::Download { .. }
                }
                // An interrupt stops unattended setup cleanly, so it is never
                // counted against the game as a crash.
                | Commands::Games {
                    command: GamesCommand::SetupReady
                }
        ))
    .then(|| cancellation::CancellationSignals::start(service.clone()))
    .transpose()?;
    match cli.command {
        Commands::Profile { command } => {
            profile::execute(command, &service, mode, cli.non_interactive).await?;
        }
        Commands::Setup { command } => {
            setup::execute(command, &service, mode, cli.non_interactive).await?;
        }
        Commands::Installation {
            command: InstallationCommand::Runtimes { port_id },
        } => render_read_success(
            mode,
            "installation.runtimes",
            service.library().runtime_prerequisites(&port_id)?,
            |report| human_adapters::runtime_prerequisites(report.as_ref()),
        )?,
        Commands::Installation {
            command: InstallationCommand::Retained { port_id },
        } => render_read_success(
            mode,
            "installation.retained",
            service.retained_builds(&port_id)?,
            |value| retained_build_human::inventory(value, service.catalog()),
        )?,
        Commands::Installation {
            command: InstallationCommand::PackageShape { port_id },
        } => render_read_success(
            mode,
            "installation.package-shape",
            service.installed_package_shapes(&port_id)?,
            |installs| {
                installs
                    .iter()
                    .map(|install| {
                        use portcove_core::InstalledShapeStatus as Status;
                        let state = match (install.status, &install.record) {
                            (Status::Recorded, Some(record)) => {
                                shape_verdict_text(&record.verdict, record.provenance)
                            }
                            (Status::Unrecognized, _) => {
                                "package shape recorded in a format this version does not read"
                                    .to_owned()
                            }
                            (Status::ManifestUnverifiable, _) => format!(
                                "installation manifest could not be verified ({})",
                                install.detail.as_deref().unwrap_or("no detail")
                            ),
                            _ => "no recorded package shape".to_owned(),
                        };
                        format!(
                            "{}{}: {state}",
                            install.version,
                            if install.active { " (current)" } else { "" },
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            },
        )?,
        Commands::Installation {
            command: InstallationCommand::Reference { port_id, setup_id },
        } => render_read_success(
            mode,
            "installation.reference",
            service.resolve_retained_build(&port_id, &setup_id)?,
            |value| retained_build_human::resolution(value, service.catalog()),
        )?,
        Commands::Installation {
            command:
                InstallationCommand::ReferencePlan {
                    port_id,
                    setup_id,
                    install_id,
                },
        } => render_read_success(
            mode,
            "installation.reference-plan",
            service.preview_retained_build_binding(&port_id, &setup_id, &install_id)?,
            |value| retained_build_human::binding_preview(value, service.catalog()),
        )?,
        Commands::Installation {
            command:
                InstallationCommand::ReferenceBind {
                    port_id,
                    setup_id,
                    install_id,
                    expected_preview,
                    yes,
                },
        } => {
            let preview =
                service.preview_retained_build_binding(&port_id, &setup_id, &install_id)?;
            if mode == OutputMode::Human {
                println!(
                    "{}",
                    retained_build_human::binding_preview(&preview, service.catalog())
                );
            }
            if preview.preview_sha256 != expected_preview {
                return Err(PortcoveError::conflict(
                    "retained build binding changed; review the exact setup and install again",
                ));
            }
            require_confirmation(
                "Bind this setup to the reviewed local build and protect it from cleanup?",
                yes,
                cli.non_interactive,
            )?;
            let authorization = service.authorize_retained_build_binding(
                &port_id,
                &setup_id,
                &install_id,
                &expected_preview,
            )?;
            render_read_success(
                mode,
                "installation.reference-bind",
                service.bind_retained_build(
                    &port_id,
                    &setup_id,
                    &install_id,
                    &authorization.token,
                )?,
                |value| retained_build_human::bound(value, service.catalog()),
            )?;
        }
        Commands::Installation {
            command: InstallationCommand::ReferenceRemovalPlan { port_id, setup_id },
        } => render_read_success(
            mode,
            "installation.reference-removal-plan",
            service.preview_retained_build_removal(&port_id, &setup_id)?,
            |value| retained_build_human::removal_preview(value, service.catalog()),
        )?,
        Commands::Installation {
            command:
                InstallationCommand::ReferenceRemove {
                    port_id,
                    setup_id,
                    expected_preview,
                    yes,
                },
        } => {
            let preview = service.preview_retained_build_removal(&port_id, &setup_id)?;
            if mode == OutputMode::Human {
                println!(
                    "{}",
                    retained_build_human::removal_preview(&preview, service.catalog())
                );
            }
            if preview.preview_sha256 != expected_preview {
                return Err(PortcoveError::conflict(
                    "retained build reference changed; review its removal again",
                ));
            }
            require_confirmation(
                "Remove this setup reference and its cleanup protection? Build files and player data stay in place.",
                yes,
                cli.non_interactive,
            )?;
            let authorization =
                service.authorize_retained_build_removal(&port_id, &setup_id, &expected_preview)?;
            render_read_success(
                mode,
                "installation.reference-remove",
                service.remove_retained_build_reference(
                    &port_id,
                    &setup_id,
                    &authorization.token,
                )?,
                |value| retained_build_human::removed(value, service.catalog()),
            )?;
        }
        Commands::Installation {
            command:
                InstallationCommand::ReferenceRetirePlan {
                    port_id,
                    setup_id,
                    revision,
                },
        } => render_read_success(
            mode,
            "installation.reference-retire-plan",
            service.preview_retained_build_revision_retirement(&port_id, &setup_id, revision)?,
            |value| retained_build_human::retirement_preview(value, service.catalog()),
        )?,
        Commands::Installation {
            command:
                InstallationCommand::ReferenceRetire {
                    port_id,
                    setup_id,
                    revision,
                    expected_preview,
                    yes,
                },
        } => {
            let preview = service
                .preview_retained_build_revision_retirement(&port_id, &setup_id, revision)?;
            if mode == OutputMode::Human {
                println!(
                    "{}",
                    retained_build_human::retirement_preview(&preview, service.catalog())
                );
            }
            if preview.preview_sha256 != expected_preview {
                return Err(PortcoveError::conflict(
                    "retained build history changed; review its retirement again",
                ));
            }
            require_confirmation(
                "Stop offering this earlier build for recovery? Build files and player data stay in place.",
                yes,
                cli.non_interactive,
            )?;
            let authorization = service.authorize_retained_build_revision_retirement(
                &port_id,
                &setup_id,
                revision,
                &expected_preview,
            )?;
            render_read_success(
                mode,
                "installation.reference-retire",
                service.retire_retained_build_revision(
                    &port_id,
                    &setup_id,
                    revision,
                    &authorization.token,
                )?,
                |value| retained_build_human::retired(value, service.catalog()),
            )?;
        }
        Commands::Installation {
            command: InstallationCommand::Generations { port_id },
        } => render_read_success(
            mode,
            "installation.generations",
            service.installation_generations(&port_id)?,
            |value| installation_reclamation_human::inventory(value, service.catalog()),
        )?,
        Commands::Installation {
            command: InstallationCommand::ReclaimPlan { port_id },
        } => render_read_success(
            mode,
            "installation.reclaim-plan",
            service.preview_installation_reclamation(&port_id)?,
            |value| installation_reclamation_human::plan(value, service.catalog()),
        )?,
        Commands::Installation {
            command:
                InstallationCommand::Reclaim {
                    port_id,
                    expected_plan,
                    yes,
                },
        } => {
            if mode == OutputMode::Human {
                // Show the plan being applied: a recorded resume or replay
                // reports that plan, not today's review.
                let plan = service.review_installation_reclamation(&port_id, &expected_plan)?;
                println!(
                    "{}",
                    installation_reclamation_human::plan(&plan, service.catalog())
                );
            }
            // Core compares the fingerprint, including a plan that finishes an
            // interrupted cleanup or one that was already applied.
            let authorization =
                service.authorize_installation_reclamation(&port_id, &expected_plan)?;
            require_confirmation(
                "Delete these superseded installed versions? Player data, saves and backups stay in place.",
                yes,
                cli.non_interactive,
            )?;
            render_read_success(
                mode,
                "installation.reclaim",
                service.reclaim_installations(&port_id, &expected_plan, &authorization.token)?,
                |value| installation_reclamation_human::result(value, service.catalog()),
            )?;
        }
        Commands::Installation {
            command:
                InstallationCommand::ReclaimAbandon {
                    port_id,
                    expected_plan,
                    release_unrestored,
                    yes,
                },
        } => {
            require_confirmation(
                if release_unrestored {
                    "Cancel the interrupted cleanup and stop tracking versions that cannot be moved back? Nothing is deleted; their files stay where they are listed."
                } else {
                    "Cancel the interrupted cleanup and move its folders back? Nothing is deleted."
                },
                yes,
                cli.non_interactive,
            )?;
            render_read_success(
                mode,
                "installation.reclaim-abandon",
                service.abandon_installation_reclamation(
                    &port_id,
                    expected_plan.as_deref(),
                    release_unrestored,
                )?,
                |value| installation_reclamation_human::abandoned(value, service.catalog()),
            )?;
        }
        Commands::Installation {
            command: InstallationCommand::Plan { port_id, package },
        } => {
            let review = service
                .plan_game_install_with_package(&port_id, package.as_deref())
                .await?;
            let text = human::game_install_plan(&review, service.catalog());
            render_read_success(mode, "installation.plan", review, |_| text.clone())?;
        }
        Commands::Installation {
            command:
                InstallationCommand::Run {
                    port_id,
                    package,
                    expected_plan,
                    acknowledge_shared_preferences,
                    yes,
                },
        } => {
            require_confirmation(
                "Install this exact reviewed release in its managed destination?",
                yes,
                cli.non_interactive,
            )?;
            let authorization = service
                .authorize_game_install_with_package(
                    &port_id,
                    &expected_plan,
                    acknowledge_shared_preferences.then_some(expected_plan.as_str()),
                    package.as_deref(),
                )
                .await?;
            let mut progress = progress_renderer(mode, service.catalog());
            let installed = service
                .apply_game_install_with_package(
                    &port_id,
                    &authorization.token,
                    package.as_deref(),
                    &mut progress,
                )
                .await?;
            render_read_success(mode, "installation.run", installed, |result| {
                format!(
                    "Reviewed installation completed\n{}",
                    human::install_result(result, service.catalog())
                )
            })?;
        }
        #[cfg(feature = "qualification-fixtures")]
        Commands::Installation {
            command: InstallationCommand::QualificationUpdatePlan { port_id },
        } => {
            let review = service.plan_game_update(&port_id, true).await?;
            render_read_success(
                mode,
                "installation.qualification-update-plan",
                review,
                |value| human::game_update_plan(value, service.catalog()),
            )?;
        }
        #[cfg(feature = "qualification-fixtures")]
        Commands::Installation {
            command:
                InstallationCommand::QualificationUpdateRun {
                    port_id,
                    expected_plan,
                    acknowledge_shared_preferences,
                    yes,
                },
        } => {
            require_confirmation(
                "Activate this exact reviewed fixture update?",
                yes,
                cli.non_interactive,
            )?;
            let authorization = service
                .authorize_game_update_with_shared_preferences_ack(
                    &port_id,
                    true,
                    &expected_plan,
                    acknowledge_shared_preferences.then_some(expected_plan.as_str()),
                )
                .await?;
            let mut progress = progress_renderer(mode, service.catalog());
            let installed = service
                .apply_game_update(&port_id, true, &authorization.token, &mut progress)
                .await?;
            render_read_success(
                mode,
                "installation.qualification-update-run",
                installed,
                |result| {
                    format!(
                        "Reviewed fixture update completed\n{}",
                        human::install_result(result, service.catalog())
                    )
                },
            )?;
        }
        Commands::Artwork {
            command: ArtworkCommand::Steamgriddb { command },
        } => steamgriddb::execute(command, &service, mode, cli.non_interactive).await?,
        Commands::Artwork { command } => {
            execute_artwork(&service, command, mode, cli.non_interactive)?
        }
        Commands::Cancel { operation_id } => {
            render_read_success(
                mode,
                "cancel",
                service.request_cancellation(&operation_id)?,
                |state| human::cancellation_requested(state, &operation_id),
            )?;
        }
        Commands::Library { .. } => {
            unreachable!("library commands handle exclusive access before opening a service")
        }
        Commands::Tool { .. } => {
            unreachable!("tool commands handle host preferences before opening a service")
        }
        Commands::Dat { .. } => {
            unreachable!("DAT commands handle host preferences before opening a service")
        }
        Commands::Auth { command } => {
            let github = GithubReleaseProvider::for_library(service.library())?;
            match command {
                AuthCommand::Status => {
                    render_read_success(
                        mode,
                        "auth.status",
                        github.auth_status().await?,
                        human::auth_status,
                    )?;
                }
                AuthCommand::Login => {
                    let login = github.begin_device_login().await?;
                    render_device_prompt(mode, &login)?;
                    loop {
                        if wait_for_device_login_poll(
                            std::time::Duration::from_secs(login.interval_seconds),
                            tokio::signal::ctrl_c(),
                        )
                        .await?
                            == DeviceLoginWait::Cancelled
                        {
                            return Err(PortcoveError::conflict(
                                "GitHub login was cancelled before authorization completed",
                            ));
                        }
                        let result = github.poll_device_login(&login.session_id).await?;
                        if result.state == GithubDeviceLoginState::Complete {
                            render_read_success(
                                mode,
                                "auth.login",
                                result,
                                human_adapters::device_login_result,
                            )?;
                            break;
                        }
                    }
                }
                AuthCommand::SetToken { stdin } => {
                    let token = read_token(stdin, cli.non_interactive)?;
                    render_read_success(
                        mode,
                        "auth.set-token",
                        github.store_personal_token(&token).await?,
                        human::auth_status,
                    )?;
                }
                AuthCommand::Logout => {
                    render_read_success(
                        mode,
                        "auth.logout",
                        github.logout().await?,
                        human::auth_status,
                    )?;
                }
            }
        }
        Commands::GameSettings { command } => {
            game_settings::execute(command, &service, mode)?;
        }
        Commands::Saves { command } => {
            saves::execute(command, &service, mode, cli.non_interactive)?;
        }
        Commands::Catalog { command } => {
            catalog::execute(command, &service, mode, cli.non_interactive).await?;
        }
        Commands::Backup {
            command: BackupCommand::GhostshipLegacyPlan { backup_id },
        } => {
            render_read_success(
                mode,
                "backup.ghostship-legacy-plan",
                service.plan_ghostship_legacy_recovery(&backup_id)?,
                human::ghostship_recovery_plan,
            )?;
        }
        Commands::Backup {
            command:
                BackupCommand::GhostshipLegacyRecover {
                    backup_id,
                    expected_plan,
                    yes,
                },
        } => {
            let plan = service.plan_ghostship_legacy_recovery(&backup_id)?;
            if plan.plan_sha256 != expected_plan {
                return Err(PortcoveError::conflict(
                    "legacy recovery inputs changed; review the plan again",
                ));
            }
            if mode == OutputMode::Human {
                println!("{}", human::ghostship_recovery_plan(&plan));
            }
            require_confirmation(
                "Activate a fresh Ghostship 2.0.0 derivative with the selected legacy data, retaining independent copies of current canonical and newer-runtime data?",
                yes,
                cli.non_interactive,
            )?;
            let authorization =
                service.authorize_ghostship_legacy_recovery(&backup_id, &expected_plan)?;
            render_read_success(
                mode,
                "backup.ghostship-legacy-recover",
                service.recover_ghostship_legacy_data(&backup_id, &authorization.token)?,
                |result| human_adapters::ghostship_recovery(result, service.catalog()),
            )?;
        }
        Commands::Backup {
            command: BackupCommand::Create { port_id },
        } => {
            render_read_success(
                mode,
                "backup.create",
                service.create_backup(&port_id)?,
                |result| human::backup_created(result, service.catalog()),
            )?;
        }
        Commands::Backup {
            command: BackupCommand::List { port_id },
        } => {
            render_read_success(
                mode,
                "backup.list",
                service.list_backups(&port_id)?,
                |backups| human::backup_list(&port_id, backups, service.catalog()),
            )?;
        }
        Commands::Backup {
            command:
                BackupCommand::Delete {
                    port_id,
                    backup_id,
                    yes,
                },
        } => {
            let preview =
                service.preview_backup_action(&port_id, &backup_id, BackupAction::Delete)?;
            if mode == OutputMode::Human {
                println!(
                    "{}",
                    human::backup_action_preview(&preview, service.catalog())
                );
                io::stdout().flush()?;
            }
            if !confirmation(
                &format!(
                    "Permanently delete backup {} for {}?",
                    human::clean(&backup_id),
                    human::port_name(service.catalog(), &port_id)
                ),
                yes,
                cli.non_interactive,
            )? {
                render_backup_cancellation(mode, "backup.delete", "Backup deletion")?;
                return Ok(ExitCode::SUCCESS);
            }
            let authorization = service.authorize_backup_action(
                &port_id,
                &backup_id,
                BackupAction::Delete,
                &preview.preview_sha256,
            )?;
            render_read_success(
                mode,
                "backup.delete",
                service.delete_backup(&port_id, &backup_id, &authorization.token)?,
                |result| human::backup_deleted(result, service.catalog()),
            )?;
        }
        Commands::Backup {
            command:
                BackupCommand::Restore {
                    port_id,
                    backup_id,
                    yes,
                },
        } => {
            let preview =
                service.preview_backup_action(&port_id, &backup_id, BackupAction::Restore)?;
            if mode == OutputMode::Human {
                println!(
                    "{}",
                    human::backup_action_preview(&preview, service.catalog())
                );
                io::stdout().flush()?;
            }
            if !confirmation(
                &format!(
                    "Restore backup {} for {}? Replace this port's managed saves and settings.",
                    human::clean(&backup_id),
                    human::port_name(service.catalog(), &port_id)
                ),
                yes,
                cli.non_interactive,
            )? {
                render_backup_cancellation(mode, "backup.restore", "Backup restore")?;
                return Ok(ExitCode::SUCCESS);
            }
            let authorization = service.authorize_backup_action(
                &port_id,
                &backup_id,
                BackupAction::Restore,
                &preview.preview_sha256,
            )?;
            render_read_success(
                mode,
                "backup.restore",
                service.restore_backup(&port_id, &backup_id, &authorization.token)?,
                |result| human::backup_restored(result, service.catalog()),
            )?;
        }

        Commands::Source {
            command: SourceCommand::Discover(args),
        } => {
            render_read_success(
                mode,
                "source.discover",
                service.discover_sources_with_progress(
                    &args.request(),
                    progress_renderer(mode, service.catalog()),
                )?,
                |report| human::source_discovery(report, service.catalog()),
            )?;
        }
        Commands::Source {
            command: SourceCommand::Inbox { command },
        } => match command {
            SourceInboxCommand::Path { profile_id } => {
                render_read_success(
                    mode,
                    "source.inbox.path",
                    service.source_inbox_paths(Some(&profile_id))?,
                    |paths| human_adapters::inbox_paths(paths, service.catalog()),
                )?;
            }
            SourceInboxCommand::Open { profile_id } => {
                let paths = service.prepare_source_inbox_profile(&profile_id)?;
                open_cli_directory(paths.profile.as_deref().ok_or_else(|| {
                    PortcoveError::state("prepared Source Inbox has no profile path")
                })?)?;
                render_read_success(mode, "source.inbox.open", paths, |paths| {
                    human_adapters::inbox_paths(paths, service.catalog())
                })?;
            }
            SourceInboxCommand::Scan(args) => {
                let profile_id = args.profile_id.clone();
                let limits = args.limits();
                render_read_success(
                    mode,
                    "source.inbox.scan",
                    service.scan_source_inbox_with_progress(
                        &profile_id,
                        &limits,
                        progress_renderer(mode, service.catalog()),
                    )?,
                    |result| human_adapters::inbox_resolution(result, service.catalog()),
                )?;
            }
            SourceInboxCommand::Import {
                profile_id,
                path,
                mode: import_mode,
                apply,
                expected_plan,
                yes,
            } => {
                let import_mode = SourceImportMode::from(import_mode);
                if !apply {
                    render_read_success(
                        mode,
                        "source.inbox.import",
                        service.plan_source_import(&profile_id, &path, import_mode)?,
                        |result| human::source_import_plan(result, service.catalog()),
                    )?;
                } else {
                    let expected_plan = expected_plan
                        .as_deref()
                        .ok_or_else(|| PortcoveError::usage("--apply requires --expected-plan"))?;
                    let authorization = if import_mode == SourceImportMode::Move {
                        require_confirmation(
                            &format!(
                                "Move the game files for {} into Portcove's game-file folder? The original is deleted only after the copy is checked and its new location is saved.",
                                human::profile_name(service.catalog(), &profile_id)
                            ),
                            yes,
                            cli.non_interactive,
                        )?;
                        Some(
                            service
                                .authorize_source_move(&profile_id, &path, expected_plan)?
                                .token,
                        )
                    } else {
                        None
                    };
                    render_read_success(
                        mode,
                        "source.inbox.import",
                        service.import_source_with_progress(
                            &profile_id,
                            &path,
                            import_mode,
                            expected_plan,
                            authorization.as_deref(),
                            progress_renderer(mode, service.catalog()),
                        )?,
                        |result| human::source_import_result(result, service.catalog()),
                    )?;
                }
            }
        },
        Commands::Source {
            command: SourceCommand::Roots { command },
        } => match command {
            GameFileRootCommand::List => render_read_success(
                mode,
                "source.roots.list",
                service.library().game_file_roots()?,
                |roots| human::game_file_roots(roots),
            )?,
            GameFileRootCommand::Scan(args) => render_read_success(
                mode,
                "source.roots.scan",
                service.scan_game_file_roots_with_progress(
                    &args.limits(),
                    progress_renderer(mode, service.catalog()),
                )?,
                human::game_file_scan,
            )?,
            GameFileRootCommand::Snapshot => render_read_success(
                mode,
                "source.roots.snapshot",
                service.game_file_scan_snapshot()?,
                human::game_file_scan_snapshot,
            )?,
            GameFileRootCommand::Matches(args) => render_read_success(
                mode,
                "source.roots.matches",
                service.game_file_scan_matches(&args.query())?,
                |page| human::game_file_scan_matches(page, service.catalog()),
            )?,
            GameFileRootCommand::Profiles { root_id } => render_read_success(
                mode,
                "source.roots.profiles",
                service.game_file_root_match_profiles(&root_id)?,
                |profiles| human::game_file_root_match_profiles(profiles, service.catalog()),
            )?,
            GameFileRootCommand::Stores { profile_id } => render_read_success(
                mode,
                "source.roots.stores",
                match profile_id.as_deref() {
                    Some(profile_id) => service.store_game_installs_for_profile(profile_id)?,
                    None => service.store_game_installs()?,
                },
                human::store_game_installs,
            )?,
            GameFileRootCommand::Add { path } => render_read_success(
                mode,
                "source.roots.add",
                service.library().add_game_file_root(&path)?,
                |root| {
                    format!(
                        "Game-file folder saved\n{}",
                        human::game_file_roots(std::slice::from_ref(root))
                    )
                },
            )?,
            GameFileRootCommand::Relink { root_id, path } => render_read_success(
                mode,
                "source.roots.relink",
                service.library().relink_game_file_root(&root_id, &path)?,
                |root| {
                    format!(
                        "Game-file folder saved\n{}",
                        human::game_file_roots(std::slice::from_ref(root))
                    )
                },
            )?,
            GameFileRootCommand::Remove { root_id } => {
                let removed = service.library().remove_game_file_root(&root_id)?;
                render_read_success(
                    mode,
                    "source.roots.remove",
                    serde_json::json!({"root_id": root_id, "removed": removed}),
                    |_| {
                        format!(
                            "Game-file folder registration {}: {}\nThe folder's files and existing game-file registrations remain in place.",
                            if removed { "removed" } else { "not found" },
                            human::clean(&root_id)
                        )
                    },
                )?;
            }
        },
        Commands::Source {
            command:
                SourceCommand::Add {
                    profile_id,
                    path,
                    expected_sha256,
                },
        } => {
            render_read_success(
                mode,
                "source.add",
                if let Some(digest) = expected_sha256 {
                    service.register_source_with_digest(&profile_id, &path, &digest)?
                } else {
                    service.register_source(&profile_id, &path)?
                },
                |result| human::source_record(result, service.catalog()),
            )?;
        }
        Commands::Source {
            command: SourceCommand::List,
        } => {
            render_read_success(
                mode,
                "source.list",
                service.library().sources()?,
                |sources| human::source_list(sources, service.catalog()),
            )?;
        }
        Commands::Source {
            command: SourceCommand::Inspect { profile_id },
        } => {
            let mut report = service.inspect_registered_source(&profile_id)?;
            portcove_core::identify_source_report(&preferences, &mut report);
            render_read_success(mode, "source.inspect", report, human::source_inspection)?;
        }
        Commands::Source {
            command: SourceCommand::Reuse { profile_id },
        } => {
            render_read_success(
                mode,
                "source.reuse",
                service.review_source_reuse(&profile_id)?,
                |review| {
                    let mut text = human::source_inspection(&review.inspection);
                    for application in &review.applications {
                        text.push_str(&format!(
                            "\n{}: {}\n",
                            application.port_name, application.summary
                        ));
                        for check in &application.additional_checks {
                            text.push_str(&format!("  {check}\n"));
                        }
                    }
                    text
                },
            )?;
        }
        Commands::Source {
            command: SourceCommand::Query(args),
        } => {
            let request = portcove_core::GameFileQueryRefreshRequest {
                routes: vec![portcove_core::GameFileRouteRequest {
                    port_id: args.port_id,
                    platform: portcove_core::Platform::current()?,
                    channel: args.channel.into(),
                    route: args.route.into(),
                }],
                limits: portcove_core::RegisteredSourceInspectionLimits {
                    max_file_bytes: args.max_file_bytes,
                    max_hash_bytes: args.max_hash_bytes,
                    max_elapsed_ms: args.max_elapsed_ms,
                },
                maximum_age_seconds: args.maximum_age_seconds,
            };
            render_read_success(
                mode,
                "source.query",
                service.refresh_game_file_query_with_progress(
                    &request,
                    progress_renderer(mode, service.catalog()),
                )?,
                |value| human::game_file_query(value, service.catalog()),
            )?;
        }
        Commands::Source {
            command:
                SourceCommand::Relink {
                    profile_id,
                    path,
                    apply,
                    expected_plan,
                },
        } => {
            if apply {
                render_read_success(
                    mode,
                    "source.relink",
                    service.relink_source(
                        &profile_id,
                        &path,
                        expected_plan.as_deref().ok_or_else(|| {
                            PortcoveError::usage("--apply requires --expected-plan")
                        })?,
                    )?,
                    |result| human::source_record(result, service.catalog()),
                )?;
            } else {
                render_read_success(
                    mode,
                    "source.relink",
                    service.plan_source_relink(&profile_id, &path)?,
                    |result| human::source_relink_plan(result, service.catalog()),
                )?;
            }
        }
        Commands::Source {
            command: SourceCommand::Verify(args),
        } => {
            if args.all {
                let outcomes = service
                    .library()
                    .sources()?
                    .into_iter()
                    .map(|source| {
                        let profile_id = source.profile_id;
                        match service.verify_source(&profile_id) {
                            Ok(result) => SourceBatchOutcome {
                                profile_id,
                                ok: true,
                                result: Some(result),
                                error: None,
                            },
                            Err(error) => SourceBatchOutcome {
                                profile_id,
                                ok: false,
                                result: None,
                                error: Some(api_error(&error)),
                            },
                        }
                    })
                    .collect::<Vec<_>>();
                render_read_success(mode, "source.verify", outcomes, |results| {
                    human_adapters::source_batch(results, service.catalog(), cli.technical_details)
                })?;
            } else {
                let profile_id = args
                    .profile_id
                    .ok_or_else(|| PortcoveError::usage("provide PROFILE_ID or --all"))?;
                let verification = service.verify_source(&profile_id)?;
                render_success_with(mode, "source.verify", verification, |result| {
                    Ok(human::source_inspection(&result.inspection))
                })?;
            }
        }
        Commands::Source {
            command: SourceCommand::Remove { profile_id, yes },
        } => {
            let preview = service.preview_source_removal(&profile_id)?;
            if mode == OutputMode::Human {
                println!(
                    "{}",
                    human::source_removal_preview(&preview, service.catalog())
                );
            }
            let impact = if preview.installed_dependent_port_ids.is_empty() {
                "No installed port currently depends on it.".to_owned()
            } else {
                format!(
                    "These installed ports depend on this saved registration and may need the game files registered again: {}.",
                    preview
                        .installed_dependent_port_ids
                        .iter()
                        .map(|id| human::port_name(service.catalog(), id))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            require_confirmation(
                &format!(
                    "Remove {} from Portcove? The original game files will not be deleted or changed. {impact}",
                    human::profile_name(service.catalog(), &profile_id)
                ),
                yes,
                cli.non_interactive,
            )?;
            let authorization =
                service.authorize_source_removal(&profile_id, &preview.preview_sha256)?;
            let removed = service.remove_source(&profile_id, &authorization.token)?;
            render_read_success(
                mode,
                "source.remove",
                serde_json::json!({ "removed": true, "preview": removed }),
                |_| {
                    format!(
                        "Game-file registration removed: {}\nThe original game files remain in place.\n{impact}",
                        human::profile_name(service.catalog(), &profile_id)
                    )
                },
            )?;
        }
        Commands::PortCapabilities { port_id } => {
            render_read_success(
                mode,
                "port-capabilities",
                service.port_capabilities(&port_id)?,
                human::port_capabilities,
            )?;
        }
        Commands::PortCapabilitiesBatch { ports } => {
            // One catalog load for many focused reads. A refusal is local to its port and
            // carries the same code and message the single-port command would report.
            let mut reports = Vec::with_capacity(ports.len());
            for port_id in ports {
                reports.push(match service.port_capabilities(&port_id) {
                    Ok(report) => {
                        serde_json::json!({ "port_id": port_id, "ok": true, "report": report })
                    }
                    Err(error) => serde_json::json!({
                        "port_id": port_id,
                        "ok": false,
                        "error": { "code": error.code, "message": error.message },
                    }),
                });
            }
            render_read_success(
                mode,
                "port-capabilities-batch",
                serde_json::json!({ "format_version": 1, "reports": reports }),
                |value| serde_json::to_string_pretty(value).unwrap_or_default(),
            )?;
        }
        Commands::Status { port_id } => {
            if let Some(port_id) = port_id {
                render_read_success(mode, "status", service.status(&port_id)?, |value| {
                    human::status(value, service.catalog())
                })?;
            } else {
                render_read_success(mode, "status", service.statuses()?, |statuses| {
                    human::statuses(statuses, service.catalog())
                })?;
            }
        }
        Commands::Activity {
            command: None,
            limit,
        } => {
            render_read_success(
                mode,
                "activity",
                service.library().activity_feed(limit as usize)?,
                |feed| human::activities(feed, service.catalog(), cli.technical_details),
            )?;
        }
        Commands::Activity {
            command: Some(ActivityCommand::Log { activity_id }),
            ..
        } => {
            render_read_success(
                mode,
                "activity.log",
                service.library().activity_diagnostic(&activity_id)?,
                |captures| human::activity_diagnostic(captures),
            )?;
        }
        Commands::Launch {
            command: LaunchCommand::Recover { request_id },
        } => {
            service.recover_launch_session(&request_id.to_string())?;
            render_read_success(
                mode,
                "launch.recover",
                service
                    .library()
                    .launch_request(&request_id.to_string())?
                    .map(|record| {
                        portcove_core::LaunchSessionView::new(record)
                            .with_runtime_prerequisites(service.library())
                    }),
                |record| {
                    human_adapters::launch_record(
                        record.as_ref(),
                        &request_id.to_string(),
                        Some(service.catalog()),
                        cli.technical_details,
                    )
                },
            )?;
        }
        Commands::Games { command } => match command {
            GamesCommand::List => render_read_success(
                mode,
                "games.list",
                service.library_memberships()?,
                |entries| human::library_memberships(entries),
            )?,
            GamesCommand::Add { port_ids } => {
                let requests = port_ids
                    .iter()
                    .map(|port_id| portcove_core::LibraryMembershipRequest {
                        port_id: port_id.clone(),
                        origin: portcove_core::LibraryMembershipOrigin::Manual,
                        sources: Vec::new(),
                    })
                    .collect::<Vec<_>>();
                render_read_success(
                    mode,
                    "games.add",
                    service.add_games_to_library(&requests)?,
                    |outcomes| human::library_membership_outcomes(outcomes),
                )?;
            }
            GamesCommand::Remove { port_id } => {
                let removed = service.remove_library_membership(&port_id)?;
                render_read_success(
                    mode,
                    "games.remove",
                    serde_json::json!({"port_id": port_id, "removed": removed}),
                    |_| {
                        format!(
                            "Saved Library entry {}: {}\nInstallations, registrations and game files are unchanged.",
                            if removed { "removed" } else { "not found" },
                            human::clean(&port_id)
                        )
                    },
                )?;
            }
            GamesCommand::BatchPlan { port_ids } => {
                let review = service.plan_install_batch(&port_ids).await?;
                render_read_success(mode, "games.batch-plan", review, |review| {
                    human::install_batch_review(review)
                })?;
            }
            GamesCommand::BatchRun { items, yes } => {
                let items = items
                    .iter()
                    .map(|item| parse_batch_item(item))
                    .collect::<Result<Vec<_>>>()?;
                require_confirmation(
                    "Save these games to the Library and install each reviewed game whose plan is unchanged?",
                    yes,
                    cli.non_interactive,
                )?;
                let batch = service
                    .start_install_batch(&items, portcove_core::LibraryMembershipOrigin::Manual)?;
                let mut progress = progress_renderer(mode, service.catalog());
                let finished = service.run_install_batch(&batch.id, &mut progress).await?;
                render_read_success(mode, "games.batch-run", finished, |record| {
                    human::install_batch(record)
                })?;
            }
            GamesCommand::BatchResume { batch_id, yes } => {
                require_confirmation(
                    "Continue this batch? Finished games are not repeated and each plan is checked again.",
                    yes,
                    cli.non_interactive,
                )?;
                let mut progress = progress_renderer(mode, service.catalog());
                let finished = service.run_install_batch(&batch_id, &mut progress).await?;
                render_read_success(mode, "games.batch-resume", finished, |record| {
                    human::install_batch(record)
                })?;
            }
            GamesCommand::BatchCancel { batch_id } => render_read_success(
                mode,
                "games.batch-cancel",
                service.cancel_install_batch(&batch_id)?,
                human::install_batch,
            )?,
            GamesCommand::BatchShow { batch_id } => render_read_success(
                mode,
                "games.batch-show",
                service.install_batch(&batch_id)?.ok_or_else(|| {
                    PortcoveError::not_found("install batch does not exist")
                        .detail("batch_id", &batch_id)
                })?,
                human::install_batch,
            )?,
            GamesCommand::Intent {
                port_id,
                mode: intent_mode,
            } => render_read_success(
                mode,
                "games.intent",
                service.set_port_intent(&port_id, intent_mode.into())?,
                human::port_intent,
            )?,
            GamesCommand::Intents => {
                let assessed = service.assess_port_intents().await?;
                render_read_success(mode, "games.intents", assessed, |value| {
                    human::port_intent_assessments(value)
                })?;
            }
            GamesCommand::Notices { state } => {
                if let Some(state) = state {
                    service.set_ready_notices_enabled(matches!(state, NoticeState::On))?;
                }
                let enabled = service.ready_notices_enabled()?;
                render_read_success(
                    mode,
                    "games.notices",
                    serde_json::json!({"ready_notices_enabled": enabled}),
                    |_| human::ready_notices(enabled),
                )?;
            }
            GamesCommand::IntentsAcknowledge { items } => {
                let acknowledgements = items
                    .iter()
                    .map(|item| {
                        parse_batch_item(item).map(|item| {
                            portcove_core::PortReadinessAcknowledgement {
                                port_id: item.port_id,
                                plan_sha256: item.expected_plan_sha256,
                            }
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;
                service.acknowledge_port_readiness(&acknowledgements)?;
                render_read_success(
                    mode,
                    "games.intents-acknowledge",
                    serde_json::json!({"acknowledged": acknowledgements.len()}),
                    |_| "Marked as seen. The same ready plan won't be reported again.".to_owned(),
                )?;
            }
            GamesCommand::SetupReady => {
                let mut progress = progress_renderer(mode, service.catalog());
                let result = service.run_standing_setup(&mut progress).await?;
                render_read_success(mode, "games.setup-ready", result, |value| {
                    human::standing_setup(value)
                })?;
            }
            GamesCommand::FolderSetup {
                root_id,
                mode: folder_mode,
            } => {
                let enrollment = match folder_mode {
                    FolderSetupMode::ExistingAndFuture => {
                        Some(portcove_core::RootSetupEnrollment::ExistingAndFuture)
                    }
                    FolderSetupMode::FutureOnly => {
                        Some(portcove_core::RootSetupEnrollment::FutureOnly)
                    }
                    FolderSetupMode::Off => None,
                };
                let consent = match enrollment {
                    Some(enrollment) => Some(service.set_root_setup_consent(&root_id, enrollment)?),
                    None => {
                        service.remove_root_setup_consent(&root_id)?;
                        None
                    }
                };
                render_read_success(mode, "games.folder-setup", consent, |value| {
                    human::root_setup_consent(value.as_ref())
                })?;
            }
            GamesCommand::FolderSetupChoose {
                root_id,
                profile_id,
                port_id,
            } => render_read_success(
                mode,
                "games.folder-setup-choose",
                Some(service.set_root_setup_implementation(&root_id, &profile_id, &port_id)?),
                |value| human::root_setup_consent(value.as_ref()),
            )?,
            GamesCommand::FolderSetupCopy { root_id, copy } => render_read_success(
                mode,
                "games.folder-setup-copy",
                Some(service.set_root_setup_local_copy(&root_id, copy == FolderSetupCopy::On)?),
                |value| human::root_setup_consent(value.as_ref()),
            )?,
            GamesCommand::FolderSetups => render_read_success(
                mode,
                "games.folder-setups",
                service.root_setup_consents()?,
                |value| human::root_setup_consents(value),
            )?,
        },
        Commands::Launch {
            command: LaunchCommand::Show { .. },
        } => unreachable!("launch observation is handled before service initialization"),
        Commands::Storage => {
            render_read_success(
                mode,
                "storage",
                service.library().storage_summary()?,
                human::storage,
            )?;
        }
        Commands::Doctor => {
            render_read_success(
                mode,
                "doctor",
                service.doctor_with_preferences(&preferences)?,
                |value| human::doctor(value, service.catalog()),
            )?;
        }
        Commands::About => unreachable!("about exits before opening the library"),
        Commands::Plan {
            port_id,
            channel,
            output_dir,
        } => {
            render_read_success(
                mode,
                "plan",
                service
                    .plan_install_at(&port_id, channel.map(Into::into), output_dir.as_deref())
                    .await?,
                |value| human::plan(value, service.catalog()),
            )?;
        }
        Commands::Preparation {
            command: PreparationCommand::Plan { port_id },
        } => {
            render_read_success(
                mode,
                "preparation.plan",
                service.plan_preparation(
                    &port_id,
                    portcove_core::PreparationOptions {
                        target: portcove_core::Platform::current()?,
                        mode: portcove_core::PreparationMode::Default,
                    },
                )?,
                |value| human::preparation_plan(value, service.catalog()),
            )?;
        }
        Commands::Preparation {
            command:
                PreparationCommand::Run {
                    port_id,
                    expected_plan,
                    yes,
                },
        } => {
            let options = portcove_core::PreparationOptions {
                target: portcove_core::Platform::current()?,
                mode: portcove_core::PreparationMode::Default,
            };
            let plan = service.plan_preparation(&port_id, options)?;
            if plan.plan_sha256 != expected_plan {
                return Err(PortcoveError::conflict(
                    "preparation inputs changed; review the plan again",
                ));
            }
            if mode == OutputMode::Human {
                println!("{}", human::preparation_plan(&plan, service.catalog()));
            }
            require_confirmation(
                "Prepare game data in a private copy and activate the verified result?",
                yes,
                cli.non_interactive,
            )?;
            let authorization = service.authorize_preparation(&port_id, options, &expected_plan)?;
            let prepared = service.prepare(
                &port_id,
                options,
                &authorization.token,
                progress_renderer(mode, service.catalog()),
            )?;
            render_read_success(mode, "preparation.run", prepared, |result| {
                format!(
                    "Game preparation completed\n{}",
                    human::install_result(result, service.catalog())
                )
            })?;
        }
        Commands::Preparation {
            command: PreparationCommand::CleanupPlan { operation_id },
        } => {
            render_read_success(
                mode,
                "preparation.cleanup-plan",
                service.preview_preparation_cleanup(&operation_id)?,
                |value| human::preparation_cleanup(value, service.catalog()),
            )?;
        }
        Commands::Preparation {
            command:
                PreparationCommand::Cleanup {
                    operation_id,
                    expected_preview,
                    yes,
                },
        } => {
            let preview = service.preview_preparation_cleanup(&operation_id)?;
            if mode == OutputMode::Human {
                println!(
                    "{}",
                    human::preparation_cleanup(&preview, service.catalog())
                );
            }
            if preview.preview_sha256 != expected_preview {
                return Err(PortcoveError::conflict(
                    "retained preparation changed; review cleanup again",
                ));
            }
            require_confirmation(
                "Permanently discard only these retained private preparation files?",
                yes,
                cli.non_interactive,
            )?;
            let authorization =
                service.authorize_preparation_cleanup(&operation_id, &expected_preview)?;
            render_read_success(
                mode,
                "preparation.cleanup",
                service.cleanup_preparation(&operation_id, &authorization.token)?,
                human_adapters::preparation_cleaned,
            )?;
        }
        Commands::Paths { port_id } => {
            let paths = service.port_paths(&port_id);
            if mode == OutputMode::Human {
                let show_external = match &paths {
                    Ok(paths) => paths.active_install_root.is_none(),
                    Err(error) => error.code == portcove_core::ErrorCode::NotFound,
                };
                if show_external
                    && let Ok(status) = service.status(&port_id)
                    && status.active.is_none()
                    && let Some(runtime) = status.external_runtime
                {
                    println!("{}", human::external_paths(&runtime, service.catalog()));
                } else {
                    let paths = paths?;
                    let collection_root = paths.active_install_root.as_ref().and_then(|active| {
                        service
                            .active_installation_protection(&port_id)
                            .ok()
                            .flatten()
                            .filter(|install| install.install_root == *active)?
                            .collection_root
                    });
                    println!(
                        "{}",
                        human::paths(&paths, collection_root.as_deref(), service.catalog())
                    );
                }
            } else {
                render_success(mode, "paths", paths?)?;
            }
        }
        Commands::Output { command } => match command {
            OutputCommand::Show { port_id } => render_read_success(
                mode,
                "output.show",
                service.output_location(&port_id, None)?,
                |value| human::output_location(value, service.catalog()),
            )?,
            OutputCommand::Preview { port_id, path } => render_read_success(
                mode,
                "output.preview",
                service.preview_output_directory(&port_id, path.as_deref())?,
                |value| human::output_preview(value, service.catalog()),
            )?,
            OutputCommand::Set {
                port_id,
                path,
                expected_preview,
                yes,
            } => {
                let preview = service.preview_output_directory(&port_id, Some(&path))?;
                if mode == OutputMode::Human {
                    println!("{}", human::output_preview(&preview, service.catalog()));
                }
                if preview.preview_sha256 != expected_preview {
                    return Err(PortcoveError::conflict(
                        "output destination preview changed; review it again",
                    ));
                }
                require_confirmation(
                    "Change the future install folder? Existing installations will not move.",
                    yes,
                    cli.non_interactive,
                )?;
                let authorization = service.authorize_output_directory_change(
                    &port_id,
                    Some(&path),
                    &expected_preview,
                )?;
                render_read_success(
                    mode,
                    "output.set",
                    service.apply_output_directory_change(
                        &port_id,
                        Some(&path),
                        &authorization.token,
                    )?,
                    |result| human::output_location(result, service.catalog()),
                )?;
            }
            OutputCommand::Reset {
                port_id,
                expected_preview,
                yes,
            } => {
                let preview = service.preview_output_directory(&port_id, None)?;
                if mode == OutputMode::Human {
                    println!("{}", human::output_preview(&preview, service.catalog()));
                }
                if preview.preview_sha256 != expected_preview {
                    return Err(PortcoveError::conflict(
                        "output destination preview changed; review it again",
                    ));
                }
                require_confirmation(
                    "Use the library default for future installs? Existing installations will not move.",
                    yes,
                    cli.non_interactive,
                )?;
                let authorization =
                    service.authorize_output_directory_change(&port_id, None, &expected_preview)?;
                render_read_success(
                    mode,
                    "output.reset",
                    service.apply_output_directory_change(&port_id, None, &authorization.token)?,
                    |result| human::output_location(result, service.catalog()),
                )?;
            }
            OutputCommand::Move {
                port_id,
                path,
                apply,
                expected_plan,
                yes,
            } => {
                let plan = service.plan_output_relocation(&port_id, &path)?;
                if !apply {
                    render_read_success(mode, "output.move", plan, |value| {
                        human::output_relocation_plan(value, service.catalog())
                    })?;
                } else {
                    if mode == OutputMode::Human {
                        println!(
                            "{}",
                            human::output_relocation_plan(&plan, service.catalog())
                        );
                    }
                    let expected_plan = expected_plan
                        .as_deref()
                        .ok_or_else(|| PortcoveError::usage("--apply requires --expected-plan"))?;
                    if plan.plan_sha256 != expected_plan {
                        return Err(PortcoveError::conflict(
                            "output relocation plan changed; review it again",
                        ));
                    }
                    require_confirmation(
                        "Relocate every installed version for this game and make the destination authoritative?",
                        yes,
                        cli.non_interactive,
                    )?;
                    let authorization =
                        service.authorize_output_relocation(&port_id, &path, expected_plan)?;
                    render_read_success(
                        mode,
                        "output.move",
                        service.relocate_output(&port_id, &path, &authorization.token)?,
                        |result| human::output_relocation_result(result, service.catalog()),
                    )?;
                }
            }
        },
        Commands::Check(args) => {
            if args.all {
                let installed = service
                    .statuses()?
                    .into_iter()
                    .filter(|status| status.active.is_some())
                    .map(|status| status.port_id)
                    .collect::<Vec<_>>();
                let checked = service
                    .check_updates(installed)
                    .await?
                    .into_iter()
                    .map(|(port_id, result)| match result {
                        Ok(result) => PortBatchOutcome::success(port_id, result),
                        Err(error) => PortBatchOutcome::check_failure(port_id, &error),
                    })
                    .collect::<Vec<_>>();
                render_read_success(mode, "check", checked, |results| {
                    human_adapters::port_batch(
                        "Update checks",
                        results,
                        service.catalog(),
                        cli.technical_details,
                        human::update_check,
                    )
                })?;
            } else {
                let port_id = args
                    .port_id
                    .ok_or_else(|| PortcoveError::usage("provide PORT_ID or --all"))?;
                render_read_success(
                    mode,
                    "check",
                    service.check_update(&port_id).await?,
                    |result| human::update_check(result, service.catalog()),
                )?;
            }
        }
        Commands::Reconcile(args) => {
            if args.all {
                let mut reconciled = Vec::new();
                for status in service
                    .statuses()?
                    .into_iter()
                    .filter(|status| status.active.is_some())
                {
                    let mut progress = progress_renderer(mode, service.catalog());
                    match service.reconcile(&status.port_id, &mut progress).await {
                        Ok(result) => {
                            reconciled.push(PortBatchOutcome::success(status.port_id, result))
                        }
                        Err(error) => {
                            reconciled.push(PortBatchOutcome::failure(status.port_id, &error))
                        }
                    }
                }
                render_read_success(mode, "reconcile", reconciled, |results| {
                    human_adapters::port_batch(
                        "Game update results",
                        results,
                        service.catalog(),
                        cli.technical_details,
                        human::reconcile_result,
                    )
                })?;
            } else {
                let port_id = args
                    .port_id
                    .ok_or_else(|| PortcoveError::usage("provide PORT_ID or --all"))?;
                if mode == OutputMode::Human {
                    for notice in service.catalog().port(&port_id)?.preservation_notices() {
                        println!("{notice}");
                    }
                }
                let mut progress = progress_renderer(mode, service.catalog());
                render_read_success(
                    mode,
                    "reconcile",
                    service.reconcile(&port_id, &mut progress).await?,
                    |result| human::reconcile_result(result, service.catalog()),
                )?;
            }
        }
        Commands::Install(args) => {
            let mut progress = progress_renderer(mode, service.catalog());
            let install = service
                .install_at(
                    &args.port_id,
                    args.channel.map(Into::into),
                    InstallOverrides {
                        source: args.source.as_deref(),
                        bios: args.bios.as_deref(),
                        output_directory: args.output_dir.as_deref(),
                    },
                    !args.stage,
                    &mut progress,
                )
                .await?;
            render_read_success(mode, "install", install, |result| {
                format!(
                    "Install request completed\n{}",
                    human::install_result(result, service.catalog())
                )
            })?;
        }
        Commands::Ensure(args) => {
            let mut progress = progress_renderer(mode, service.catalog());
            let install = service
                .ensure_at(
                    &args.port_id,
                    args.channel.map(Into::into),
                    args.source.as_deref(),
                    args.bios.as_deref(),
                    args.output_dir.as_deref(),
                    &mut progress,
                )
                .await?;
            render_read_success(mode, "ensure", install, |result| {
                format!(
                    "Ensure request completed\n{}",
                    human::install_result(result, service.catalog())
                )
            })?;
        }
        Commands::Update(args) => {
            if args.all {
                if args.source.is_some() || args.bios.is_some() {
                    return Err(PortcoveError::usage(
                        "--source and --bios cannot be used with --all",
                    ));
                }
                let mut updated = Vec::new();
                for status in service
                    .statuses()?
                    .into_iter()
                    .filter(|status| status.active.is_some())
                {
                    let activate = !args.stage && status.update_policy != UpdatePolicy::Stage;
                    let mut progress = progress_renderer(mode, service.catalog());
                    let port_id = status.port_id;
                    if mode == OutputMode::Human
                        && let Ok(port) = service.catalog().port(&port_id)
                    {
                        for notice in port.preservation_notices() {
                            println!("{notice}");
                        }
                    }
                    updated.push(
                        match service
                            .update(&port_id, None, None, activate, &mut progress)
                            .await
                        {
                            Ok(result) => PortBatchOutcome::success(port_id, result),
                            Err(error) => PortBatchOutcome::failure(port_id, &error),
                        },
                    );
                }
                render_read_success(mode, "update", updated, |results| {
                    human_adapters::port_batch(
                        "Update results",
                        results,
                        service.catalog(),
                        cli.technical_details,
                        human::install_result,
                    )
                })?;
            } else {
                let port_id = args
                    .port_id
                    .ok_or_else(|| PortcoveError::usage("provide PORT_ID or --all"))?;
                let mut progress = progress_renderer(mode, service.catalog());
                let install = service
                    .update(
                        &port_id,
                        args.source.as_deref(),
                        args.bios.as_deref(),
                        !args.stage,
                        &mut progress,
                    )
                    .await?;
                render_read_success(mode, "update", install, |result| {
                    human::install_result(result, service.catalog())
                })?;
            }
        }
        Commands::Verify { port_id } => {
            render_read_success(mode, "verify", service.verify(&port_id)?, |report| {
                human::verification_report(report, &port_id, service.catalog())
            })?
        }
        Commands::Activate { port_id } => render_read_success(
            mode,
            "activate",
            service.activate_staged(&port_id)?,
            |result| {
                format!(
                    "Staged activation completed\n{}",
                    human::install_result(result, service.catalog())
                )
            },
        )?,
        Commands::Rollback { port_id } => {
            render_read_success(mode, "rollback", service.rollback(&port_id)?, |result| {
                format!(
                    "Rollback completed\n{}",
                    human::install_result(result, service.catalog())
                )
            })?
        }
        Commands::RemovePreview { port_id } => {
            render_read_success(
                mode,
                "remove.preview",
                service.preview_removal(&port_id)?,
                |result| human::removal_preview(result, service.catalog()),
            )?;
        }
        Commands::Remove {
            port_id,
            yes,
            expected_preview,
        } => {
            let preview = service.preview_removal(&port_id)?;
            if expected_preview
                .as_ref()
                .is_some_and(|expected| expected != &preview.preview_sha256)
            {
                return Err(PortcoveError::conflict(
                    "managed installs changed after preview; review removal again",
                ));
            }
            if mode == OutputMode::Human {
                println!("{}", human::removal_preview(&preview, service.catalog()));
            }
            require_confirmation(
                &format!(
                    "Remove all managed application versions for {}? Saves and settings in Portcove's persistent data folder will be kept. Sign-ins stored only in installed versions will be deleted.",
                    human::port_name(service.catalog(), &port_id)
                ),
                yes,
                cli.non_interactive,
            )?;
            let authorization = service.authorize_removal(&port_id, &preview.preview_sha256)?;
            let removed = service.remove(&port_id, &authorization.token)?;
            let removed_count = removed.len();
            render_read_success(
                mode,
                "remove",
                serde_json::json!({ "removed": removed }),
                |_| {
                    format!(
                        "{} for {}.\nSaves and settings retained at: {}",
                        if removed_count > 0 {
                            format!("Managed application versions removed: {removed_count}")
                        } else {
                            "No managed application versions to remove".to_owned()
                        },
                        human::port_name(service.catalog(), &port_id),
                        human::clean(&preview.persistent_data_path.display().to_string())
                    )
                },
            )?;
        }
        Commands::External { command } => match command {
            ExternalCommand::SelectRelinkPreview {
                port_id,
                executable,
                working_directory,
                arguments,
            } => {
                render_read_success(
                    mode,
                    "external.select-relink-preview",
                    service.preview_user_selected_runtime_relink(
                        &port_id,
                        &executable,
                        &working_directory,
                        &arguments,
                    )?,
                    |review| human::external_relink_preview(review, service.catalog()),
                )?;
            }
            ExternalCommand::SelectRelink {
                port_id,
                executable,
                working_directory,
                arguments,
                expected_preview,
                yes,
            } => {
                let review = service.preview_user_selected_runtime_relink(
                    &port_id,
                    &executable,
                    &working_directory,
                    &arguments,
                )?;
                if review.preview_sha256 != expected_preview {
                    return Err(PortcoveError::conflict(
                        "selected launch details changed; inspect them again",
                    ));
                }
                if mode == OutputMode::Human {
                    println!(
                        "{}",
                        human::external_relink_preview(&review, service.catalog())
                    );
                }
                require_confirmation(
                    &format!(
                        "Change the selected executable to {} with working directory {} and arguments {}? All old and new external files remain in place.",
                        executable.display(),
                        working_directory.display(),
                        serde_json::to_string(&arguments)?
                    ),
                    yes,
                    cli.non_interactive,
                )?;
                let authorization = service.authorize_user_selected_runtime_relink(
                    &port_id,
                    &executable,
                    &working_directory,
                    &arguments,
                    &expected_preview,
                )?;
                render_read_success(
                    mode,
                    "external.select-relink",
                    service.relink_user_selected_runtime(
                        &port_id,
                        &executable,
                        &working_directory,
                        &arguments,
                        &authorization.token,
                    )?,
                    |record| human::external_runtime(record, service.catalog()),
                )?;
            }
            ExternalCommand::SelectPreview {
                port_id,
                executable,
                working_directory,
                arguments,
            } => {
                render_read_success(
                    mode,
                    "external.select-preview",
                    service.choose_user_selected_runtime(
                        &port_id,
                        &executable,
                        &working_directory,
                        &arguments,
                    )?,
                    |result| human::external_preview(result, service.catalog()),
                )?;
            }
            ExternalCommand::Select {
                port_id,
                executable,
                working_directory,
                arguments,
                expected_preview,
                yes,
            } => {
                let preview = service.preview_user_selected_runtime(
                    &port_id,
                    &executable,
                    &working_directory,
                    &arguments,
                )?;
                if mode == OutputMode::Human {
                    println!("{}", human::external_preview(&preview, service.catalog()));
                }
                require_confirmation(
                    &format!(
                        "Run the executable you selected at {} with working directory {}? You or the upstream launcher manage this installation and updates. Portcove has not authenticated it as an official package and will not replace, back up or delete its files.",
                        preview.executable.display(),
                        preview.path.display()
                    ),
                    yes,
                    cli.non_interactive,
                )?;
                let authorization = service.authorize_user_selected_runtime(
                    &port_id,
                    &executable,
                    &working_directory,
                    &arguments,
                    &expected_preview,
                )?;
                render_read_success(
                    mode,
                    "external.select",
                    service.register_user_selected_runtime(
                        &port_id,
                        &executable,
                        &working_directory,
                        &arguments,
                        &authorization.token,
                    )?,
                    |result| human::external_runtime(result, service.catalog()),
                )?;
            }
            ExternalCommand::SelectProjectPreview {
                project_url,
                executable,
                working_directory,
                arguments,
            } => {
                let preview = service
                    .preview_personal_github_runtime(
                        &project_url,
                        &executable,
                        &working_directory,
                        &arguments,
                    )
                    .await?;
                render_read_success(mode, "external.select-project-preview", preview, |result| {
                    human::personal_project_runtime_preview(result, service.catalog())
                })?;
            }
            ExternalCommand::SelectProject {
                project_url,
                executable,
                working_directory,
                arguments,
                expected_preview,
                yes,
            } => {
                require_confirmation(
                    "Save the reviewed registration in this library? You manage its files and updates.",
                    yes,
                    cli.non_interactive,
                )?;
                let record = service
                    .register_personal_github_runtime(
                        &project_url,
                        &executable,
                        &working_directory,
                        &arguments,
                        &expected_preview,
                    )
                    .await?;
                render_read_success(mode, "external.select-project", record, |record| {
                    human::external_runtime(record, service.catalog())
                })?;
            }
            ExternalCommand::ManagedPreview {
                port_id,
                channel,
                output_directory,
            } => {
                let channel = channel.map(Into::into);
                render_read_success(
                    mode,
                    "external.managed-preview",
                    service
                        .preview_managed_route_change(
                            &port_id,
                            channel,
                            output_directory.as_deref(),
                        )
                        .await?,
                    |review| human::managed_route_preview(review, service.catalog()),
                )?;
            }
            ExternalCommand::ChangeToManaged {
                port_id,
                channel,
                output_directory,
                expected_preview,
                yes,
            } => {
                let channel = channel.map(Into::into);
                let review = service
                    .preview_managed_route_change(&port_id, channel, output_directory.as_deref())
                    .await?;
                if review.preview_sha256 != expected_preview {
                    return Err(PortcoveError::conflict(
                        "the proposed managed route changed; review it again while keeping the external copy",
                    ));
                }
                if mode == OutputMode::Human {
                    println!(
                        "{}",
                        human::managed_route_preview(&review, service.catalog())
                    );
                }
                if !review.permitted {
                    return Err(PortcoveError::unsupported(
                        review
                            .reason
                            .unwrap_or_else(|| "this transition is unavailable".into()),
                    ));
                }
                if !review.external_files_will_be_preserved || review.external_data_will_be_copied {
                    return Err(PortcoveError::unsupported(
                        "this proposed change has different file or data handling; keep the external copy and update Portcove before reviewing it again",
                    ));
                }
                require_confirmation(
                    "Prepare this separate managed runtime and switch Portcove to it? External files stay untouched; external saves are not copied. The game may use its existing upstream profile on explicit Play.",
                    yes,
                    cli.non_interactive,
                )?;
                let authorization = service
                    .authorize_managed_route_change(
                        &port_id,
                        channel,
                        output_directory.as_deref(),
                        &expected_preview,
                    )
                    .await?;
                let mut progress = progress_renderer(mode, service.catalog());
                let result = service
                    .change_to_managed_runtime(
                        &port_id,
                        channel,
                        output_directory.as_deref(),
                        &authorization.token,
                        &mut progress,
                    )
                    .await?;
                render_read_success(mode, "external.change-to-managed", result, |result| {
                    format!(
                        "{}\nPrevious external files preserved at {}. External saves were not copied; Play remains a separate action.",
                        human::install_result(&result.installation, service.catalog()),
                        human::clean(&result.previous_registration.path.display().to_string())
                    )
                })?;
            }
            ExternalCommand::RelinkPreview { port_id, path } => {
                render_read_success(
                    mode,
                    "external.relink-preview",
                    service.preview_external_runtime_relink(&port_id, &path)?,
                    |result| human::external_relink_preview(result, service.catalog()),
                )?;
            }
            ExternalCommand::Relink {
                port_id,
                path,
                expected_preview,
                acknowledge_shared_preferences,
                yes,
            } => {
                let preview = service.preview_external_runtime_relink(&port_id, &path)?;
                if preview.preview_sha256 != expected_preview {
                    return Err(PortcoveError::conflict(
                        "external game folder or registration changed after review",
                    ));
                }
                if mode == OutputMode::Human {
                    println!(
                        "{}",
                        human::external_relink_preview(&preview, service.catalog())
                    );
                }
                if let Some(shared) = &preview.proposed.shared_preferences {
                    if mode == OutputMode::Human {
                        println!("{}", human::clean(&shared.write_scope_disclosure()?));
                    }
                    if !acknowledge_shared_preferences {
                        return Err(PortcoveError::usage(
                            "review the shared preferences and use --acknowledge-shared-preferences with the outer --expected-preview",
                        ));
                    }
                } else if acknowledge_shared_preferences {
                    return Err(PortcoveError::usage(
                        "this runtime has no shared preferences scope to acknowledge",
                    ));
                }
                require_confirmation(
                    &format!(
                        "Change {} from {} to {}? All external game files, settings and saves stay in place. Portcove does not copy, update, back up or delete either folder.",
                        human::port_name(service.catalog(), &port_id),
                        preview.previous_path.display(),
                        preview.proposed.path.display()
                    ),
                    yes,
                    cli.non_interactive,
                )?;
                let authorization = service.authorize_external_runtime_relink(
                    &port_id,
                    &path,
                    &expected_preview,
                    acknowledge_shared_preferences.then_some(expected_preview.as_str()),
                )?;
                render_read_success(
                    mode,
                    "external.relink",
                    service.relink_external_runtime(&port_id, &path, &authorization.token)?,
                    |result| human::external_runtime(result, service.catalog()),
                )?;
            }
            ExternalCommand::Preview { port_id, path } => {
                render_read_success(
                    mode,
                    "external.preview",
                    service.preview_external_runtime(&port_id, &path)?,
                    |result| human::external_preview(result, service.catalog()),
                )?;
            }
            ExternalCommand::Register {
                port_id,
                path,
                expected_preview,
                acknowledge_shared_preferences,
                yes,
            } => {
                let preview = service.preview_external_runtime(&port_id, &path)?;
                if mode == OutputMode::Human {
                    println!("{}", human::external_preview(&preview, service.catalog()));
                }
                if let Some(shared) = &preview.shared_preferences {
                    if mode == OutputMode::Human {
                        println!("{}", human::clean(&shared.write_scope_disclosure()?));
                    }
                    if !acknowledge_shared_preferences {
                        return Err(PortcoveError::usage(
                            "review the shared preferences and use --acknowledge-shared-preferences with --expected-preview",
                        ));
                    }
                } else if acknowledge_shared_preferences {
                    return Err(PortcoveError::usage(
                        "this runtime has no shared preferences scope to acknowledge",
                    ));
                }
                require_confirmation(
                    &format!(
                        "Use the installation for {} at {}? Portcove will use it in place. It will not copy, update, back up, or delete its files.",
                        human::port_name(service.catalog(), &port_id),
                        preview.path.display()
                    ),
                    yes,
                    cli.non_interactive,
                )?;
                let authorization = service
                    .authorize_external_runtime_with_shared_preferences_ack(
                        &port_id,
                        &path,
                        expected_preview
                            .as_deref()
                            .unwrap_or(&preview.preview_sha256),
                        acknowledge_shared_preferences.then_some(preview.preview_sha256.as_str()),
                    )?;
                render_read_success(
                    mode,
                    "external.register",
                    service.register_external_runtime(&port_id, &path, &authorization.token)?,
                    |result| human::external_runtime(result, service.catalog()),
                )?;
            }
            ExternalCommand::RemovalPreview { port_id } => {
                render_read_success(
                    mode,
                    "external.removal-preview",
                    service.preview_external_removal(&port_id)?,
                    |result| human::external_removal_preview(result, service.catalog()),
                )?;
            }
            ExternalCommand::Remove {
                port_id,
                expected_preview,
                yes,
            } => {
                let preview = service.preview_external_removal(&port_id)?;
                if mode == OutputMode::Human {
                    println!(
                        "{}",
                        human::external_removal_preview(&preview, service.catalog())
                    );
                }
                require_confirmation(
                    &format!(
                        "Stop using this installation for {}? The files at {} and all other external files will stay where they are.",
                        human::port_name(service.catalog(), &port_id),
                        preview.path.display()
                    ),
                    yes,
                    cli.non_interactive,
                )?;
                let authorization = service.authorize_external_removal(
                    &port_id,
                    expected_preview
                        .as_deref()
                        .unwrap_or(&preview.preview_sha256),
                )?;
                render_read_success(
                    mode,
                    "external.remove",
                    service.remove_external_runtime(&port_id, &authorization.token)?,
                    |record| human_adapters::external_removed(record, service.catalog()),
                )?;
            }
        },
        Commands::Adopt(args) => {
            let preview = service.preview_adoption(&args.path, args.port.as_deref())?;
            if mode == OutputMode::Human {
                println!("{}", human::adoption_preview(&preview, service.catalog()));
            }
            require_confirmation(
                "Copy this installation into Portcove? The original will be left untouched.",
                args.yes,
                cli.non_interactive,
            )?;
            let authorization = service.authorize_adoption(
                &args.path,
                args.port.as_deref(),
                &preview.plan_sha256,
            )?;
            render_read_success(
                mode,
                "adopt",
                service.adopt(&args.path, args.port.as_deref(), &authorization.token)?,
                |result| {
                    format!(
                        "Existing installation copied\n{}",
                        human::install_result(result, service.catalog())
                    )
                },
            )?;
        }
        Commands::LauncherLibrary {
            command:
                LauncherLibraryCommand::Inspect {
                    launcher,
                    data_root,
                    apps_root,
                },
        } => {
            let data_root = std::path::absolute(&data_root)?;
            let apps_root = apps_root.map(std::path::absolute).transpose()?;
            render_read_success(
                mode,
                "launcher-library.inspect",
                service.inspect_launcher_library(
                    launcher.into(),
                    &data_root,
                    apps_root.as_deref(),
                )?,
                |inventory| human::launcher_library_inventory(inventory, service.catalog()),
            )?;
        }
        Commands::LauncherLibrary {
            command:
                LauncherLibraryCommand::Adopt {
                    launcher,
                    data_root,
                    apps_root,
                    apps,
                    yes,
                },
        } => {
            let data_root = std::path::absolute(&data_root)?;
            let apps_root = apps_root.map(std::path::absolute).transpose()?;
            let inventory = service.inspect_launcher_library(
                launcher.into(),
                &data_root,
                apps_root.as_deref(),
            )?;
            let (items, left_out) = launcher_batch_items(&inventory, &apps)?;
            let preview = service.preview_adoption_batch(&items)?;
            if mode == OutputMode::Human {
                println!(
                    "{}",
                    human::adoption_batch_preview(&preview, service.catalog())
                );
                if !left_out.is_empty() {
                    println!(
                        "\nLeft out because they repeat a folder or game already in this batch: {}\nCopy them separately with --app after this batch.",
                        left_out.join(", ")
                    );
                }
            }
            require_confirmation(
                "Copy these installations into Portcove? Originals will be left untouched.",
                yes,
                cli.non_interactive,
            )?;
            let authorization = service.authorize_adoption_batch(&items, &preview.batch_sha256)?;
            render_read_success(
                mode,
                "launcher-library.adopt",
                service.adopt_batch(&items, &preview, &authorization.token)?,
                |result| {
                    // Name apps as `--app` will find them: by their launcher label.
                    let labels = inventory
                        .entries
                        .iter()
                        // Only matched apps can be batch items, so an unmatched entry
                        // sharing a folder never replaces the label.
                        .filter(|entry| entry.adopt_port_id.is_some())
                        .filter_map(|entry| {
                            entry.install_path.clone().map(|path| {
                                let label = if entry.name.trim().is_empty() {
                                    entry.folder_name.clone()
                                } else {
                                    entry.name.clone()
                                };
                                (path, label)
                            })
                        })
                        .collect::<std::collections::BTreeMap<_, _>>();
                    human::adoption_batch_result(result, service.catalog(), &labels)
                },
            )?;
        }
        Commands::Channel {
            command: ChannelCommand::Set { port_id, channel },
        } => {
            render_read_success(
                mode,
                "channel.set",
                service.set_channel(&port_id, channel.into())?,
                |result| human::status(result, service.catalog()),
            )?;
        }
        Commands::Channel {
            command: ChannelCommand::ReviewExact { port_id, version },
        } => {
            render_read_success(
                mode,
                "channel.review-exact",
                service.review_exact_release(&port_id, &version).await?,
                human::exact_release_review,
            )?;
        }
        Commands::Channel {
            command:
                ChannelCommand::Pin {
                    port_id,
                    version,
                    review_sha256,
                },
        } => {
            render_read_success(
                mode,
                "channel.pin",
                service
                    .pin_exact_release(&port_id, &version, &review_sha256)
                    .await?,
                |result| human::status(result, service.catalog()),
            )?;
        }
        Commands::Channel {
            command: ChannelCommand::Follow { port_id },
        } => {
            render_read_success(
                mode,
                "channel.follow",
                service.clear_exact_release(&port_id)?,
                |result| human::status(result, service.catalog()),
            )?;
        }
        Commands::Policy {
            command: PolicyCommand::Set { port_id, policy },
        } => {
            render_read_success(
                mode,
                "policy.set",
                service.set_update_policy(&port_id, policy.into())?,
                |result| human::status(result, service.catalog()),
            )?;
        }
        Commands::Exec(args) => {
            if mode != OutputMode::Human {
                return Err(PortcoveError::usage(
                    "exec inherits the game's streams and exit code; remove --json or --jsonl",
                ));
            }
            return exec_game(&service, args).await;
        }
        Commands::Capabilities => unreachable!("capabilities exits before opening the library"),
        Commands::Schema {
            command: SchemaCommand::Export { contract },
        } => {
            render_success(mode, "schema.export", schema::document(contract))?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn host_preference_store() -> Result<HostPreferenceStore> {
    HostPreferenceStore::open_configured()
}

fn execute_tool(
    preferences: &HostPreferenceStore,
    command: &ToolCommand,
    mode: OutputMode,
) -> Result<()> {
    match command {
        ToolCommand::List => render_read_success(
            mode,
            "tool.list",
            portcove_core::host_tool_statuses(preferences)?,
            |tools| human::host_tools(tools),
        ),
        ToolCommand::SetPath {
            tool_id,
            executable_path,
        } => render_read_success(
            mode,
            "tool.set-path",
            portcove_core::configure_host_tool(preferences, tool_id, executable_path)?,
            human::host_tool_probe,
        ),
        ToolCommand::ClearPath { tool_id } => {
            portcove_core::clear_host_tool(preferences, tool_id)?;
            let status = portcove_core::host_tool_statuses(preferences)?
                .into_iter()
                .find(|status| status.id == *tool_id)
                .ok_or_else(|| PortcoveError::usage(format!("unknown host tool: {tool_id}")))?;
            render_read_success(mode, "tool.clear-path", status, human::host_tool)
        }
    }
}

fn execute_dat(
    preferences: &HostPreferenceStore,
    command: &DatCommand,
    mode: OutputMode,
) -> Result<()> {
    match command {
        DatCommand::List => render_read_success(
            mode,
            "dat.list",
            portcove_core::dat_reference_statuses(preferences)?,
            |references| human::dat_references(references),
        ),
        DatCommand::Add { path } => render_read_success(
            mode,
            "dat.add",
            portcove_core::add_dat_reference(preferences, path)?,
            |reference| human::dat_references(std::slice::from_ref(reference)),
        ),
        DatCommand::Remove { dat_id } => {
            portcove_core::remove_dat_reference(preferences, dat_id)?;
            render_read_success(
                mode,
                "dat.remove",
                portcove_core::dat_reference_statuses(preferences)?,
                |references| human::dat_references(references),
            )
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeviceLoginWait {
    Poll,
    Cancelled,
}

async fn wait_for_device_login_poll<F>(
    interval: std::time::Duration,
    cancellation: F,
) -> Result<DeviceLoginWait>
where
    F: std::future::Future<Output = std::io::Result<()>>,
{
    tokio::select! {
        _ = tokio::time::sleep(interval) => Ok(DeviceLoginWait::Poll),
        signal = cancellation => {
            signal.map_err(PortcoveError::from)?;
            Ok(DeviceLoginWait::Cancelled)
        }
    }
}

fn library_command_name(command: &LibraryCommand) -> &'static str {
    match command {
        LibraryCommand::Show => "library.show",
        LibraryCommand::Identity => "library.identity",
        LibraryCommand::Set { .. } => "library.set",
        LibraryCommand::Reset => "library.reset",
        LibraryCommand::Import { .. } => "library.import",
        LibraryCommand::ResumeImport => "library.resume_import",
        LibraryCommand::AbortImport => "library.abort_import",
        LibraryCommand::Export { .. } => "library.export",
        LibraryCommand::Move { .. } => "library.move",
        LibraryCommand::ResumeMove => "library.resume_move",
        LibraryCommand::AbortMove => "library.abort_move",
    }
}

fn execute_library(
    preferences: &HostPreferenceStore,
    invocation_root: Option<&std::path::Path>,
    platform_default: &std::path::Path,
    command: &LibraryCommand,
    mode: OutputMode,
) -> Result<()> {
    let name = library_command_name(command);
    match command {
        LibraryCommand::Show => render_read_success(
            mode,
            name,
            preferences.resolve(invocation_root, platform_default)?,
            human_adapters::library_selection,
        )?,
        LibraryCommand::Identity => {
            let root = preferences.resolve(invocation_root, platform_default)?.root;
            let library = portcove_core::Library::open(&root)?;
            render_read_success(
                mode,
                name,
                library.identity_record()?,
                human_adapters::library_identity,
            )?;
        }
        LibraryCommand::Set { path } => {
            preferences.set_library(path)?;
            render_read_success(
                mode,
                name,
                preferences.resolve(None, platform_default)?,
                human_adapters::library_selection,
            )?;
        }
        LibraryCommand::Reset => {
            preferences.reset()?;
            render_read_success(
                mode,
                name,
                preferences.resolve(None, platform_default)?,
                human_adapters::library_selection,
            )?;
        }
        LibraryCommand::Import {
            metadata,
            content_root,
            apply: true,
            expected_plan,
        } => {
            let root = preferences.resolve(invocation_root, platform_default)?.root;
            render_read_success(
                mode,
                name,
                PortcoveService::import_library(
                    metadata,
                    content_root,
                    &root,
                    expected_plan.as_deref().ok_or_else(|| {
                        PortcoveError::usage("applying an import requires --expected-plan")
                    })?,
                )?,
                human::library_import_result,
            )?;
        }
        LibraryCommand::Import {
            metadata,
            content_root,
            ..
        } => {
            let root = preferences.resolve(invocation_root, platform_default)?.root;
            render_read_success(
                mode,
                name,
                PortcoveService::plan_library_import(metadata, content_root, &root)?,
                human::library_import_plan,
            )?;
        }
        LibraryCommand::ResumeImport => {
            let root = preferences.resolve(invocation_root, platform_default)?.root;
            render_read_success(
                mode,
                name,
                PortcoveService::resume_library_import(&root)?,
                human::library_import_result,
            )?
        }
        LibraryCommand::AbortImport => {
            let root = preferences.resolve(invocation_root, platform_default)?.root;
            render_read_success(
                mode,
                name,
                PortcoveService::abort_library_import(&root)?,
                human::library_import_result,
            )?
        }
        LibraryCommand::ResumeMove => {
            let root = preferences.resolve(invocation_root, platform_default)?.root;
            render_read_success(
                mode,
                name,
                PortcoveService::resume_library_move(&root)?,
                human::library_move_result,
            )?
        }
        LibraryCommand::AbortMove => {
            let root = preferences.resolve(invocation_root, platform_default)?.root;
            render_read_success(
                mode,
                name,
                PortcoveService::abort_library_move(&root)?,
                human::library_move_result,
            )?
        }
        LibraryCommand::Move {
            destination,
            apply: true,
            expected_plan,
        } => {
            let root = preferences.resolve(invocation_root, platform_default)?.root;
            let source = portcove_core::Library::open(&root)?.root().to_path_buf();
            render_read_success(
                mode,
                name,
                PortcoveService::move_library(
                    &source,
                    destination,
                    expected_plan.as_deref().ok_or_else(|| {
                        PortcoveError::usage("applying a move requires --expected-plan")
                    })?,
                )?,
                human::library_move_result,
            )?;
        }
        LibraryCommand::Move { destination, .. } => {
            let root = preferences.resolve(invocation_root, platform_default)?.root;
            let service = PortcoveService::new_read_only(portcove_core::Library::open(root)?)?;
            render_read_success(
                mode,
                name,
                service.plan_library_move(destination)?,
                human::library_move_plan,
            )?;
        }
        LibraryCommand::Export { output } => {
            let root = preferences.resolve(invocation_root, platform_default)?.root;
            let service = PortcoveService::new_read_only(portcove_core::Library::open(root)?)?;
            if let Some(path) = output {
                render_read_success(
                    mode,
                    name,
                    service.write_library_metadata(path)?,
                    human::library_metadata_file,
                )?;
            } else {
                service.finish_pending_artwork_removals()?;
                render_read_success(
                    mode,
                    name,
                    service.export_library_metadata()?,
                    human::library_metadata,
                )?;
            }
        }
    }
    Ok(())
}

fn read_token(stdin: bool, non_interactive: bool) -> Result<String> {
    let token = if stdin {
        let mut token = String::new();
        io::stdin().read_to_string(&mut token)?;
        token
    } else if non_interactive {
        return Err(PortcoveError::usage(
            "auth set-token requires --stdin under --non-interactive; environment tokens are also supported",
        ));
    } else {
        rpassword::prompt_password("GitHub token: ")
            .map_err(|error| PortcoveError::state(error.to_string()))?
    };
    let token = token.trim().to_owned();
    if token.is_empty() {
        Err(PortcoveError::usage("GitHub token cannot be empty"))
    } else {
        Ok(token)
    }
}

fn render_device_prompt(mode: OutputMode, login: &GithubDeviceLogin) -> Result<()> {
    write_device_prompt(
        mode,
        login,
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
    )
}

fn write_device_prompt(
    mode: OutputMode,
    login: &GithubDeviceLogin,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> Result<()> {
    let message = format!(
        "Open {} and enter code {}",
        login.verification_uri, login.user_code
    );
    match mode {
        OutputMode::Human => writeln!(
            stdout,
            "Open {} and enter code {} to sign in to GitHub.\nExpires: {}",
            human::clean(&login.verification_uri),
            human::clean(&login.user_code),
            i64::try_from(login.expires_at).map_or_else(
                |_| "Unknown expiry (invalid timestamp)".into(),
                human::utc_time
            )
        )?,
        OutputMode::Json => writeln!(stderr, "{message}")?,
        OutputMode::Jsonl => writeln!(
            stdout,
            "{}",
            serde_json::to_string(&serde_json::json!({
                "schema_version": API_SCHEMA_VERSION,
                "type": "device_authorization",
                "data": login,
            }))?
        )?,
    }
    Ok(())
}

fn render_about(mode: OutputMode) -> Result<()> {
    let about = AboutDocument {
        product: "Portcove".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        description: "Install, update, and play native game ports.".into(),
        repository: env!("CARGO_PKG_REPOSITORY").into(),
        license: env!("CARGO_PKG_LICENSE").into(),
    };
    if mode == OutputMode::Human {
        println!(
            "Portcove {}\nManage native game ports from a local Portcove library.\n{}\nLicense: {}",
            about.version, about.repository, about.license
        );
        Ok(())
    } else {
        render_success(mode, "about", about)
    }
}

async fn exec_game(service: &PortcoveService, args: ExecArgs) -> Result<ExitCode> {
    let library = service.library().clone();
    let control_library = library.clone();
    let request_id = args.request_id.map(|id| id.to_string()).unwrap_or_else(|| {
        OperationCoordinator::new("launch", None)
            .operation_id()
            .to_owned()
    });
    let worker_request_id = request_id.clone();
    let (accepted_sender, accepted_receiver) = tokio::sync::oneshot::channel();
    let (started_sender, started_receiver) = tokio::sync::oneshot::channel();
    let mut supervision = tokio::task::spawn_blocking(move || {
        let service = PortcoveService::new(library)?;
        // Preparation progress (for example unpacking a disc image) goes to
        // stderr before the game starts; the game's own streams stay untouched.
        // It is best-effort: a closed or failing stderr never aborts the launch.
        let progress = std::cell::RefCell::new(HumanProgress::with_catalog(
            io::stderr().is_terminal(),
            service.catalog(),
        ));
        let write_progress = |text: String| {
            use std::io::Write as _;
            let _ = io::stderr().write_all(text.as_bytes());
        };
        service.supervise_launch_observed(
            IdentifiedLaunchRequest {
                request_id: &worker_request_id,
                port_id: &args.port_id,
                source_override: args.source.as_deref(),
                arguments: &args.game_args,
                stdio: LaunchStdio::Inherit,
                disc: args.disc,
            },
            &|event| write_progress(progress.borrow_mut().render(&event)),
            |session| {
                let _ = accepted_sender.send(session.id.clone());
            },
            |session| {
                // Preparation is over: end any open progress line before the game
                // writes to the same terminal.
                write_progress(progress.borrow_mut().finish());
                let _ = started_sender.send(session.child_pid.expect("started session has a PID"));
            },
        )
    });
    tokio::pin!(accepted_receiver);
    tokio::pin!(started_receiver);
    let mut waiting_for_acceptance = true;
    let mut waiting_for_child = true;
    let mut accepted_request = None;
    let mut child_pid = None;
    let mut pending_signal = None;
    let mut cancellation_requested = false;
    loop {
        tokio::select! {
            result = &mut supervision => {
                let outcome = result
                    .map_err(|error| PortcoveError::state(format!("launch supervisor task failed: {error}")))??;
                return Ok(ExitCode::from(normalize_process_exit(outcome.exit_code)));
            }
            accepted = &mut accepted_receiver, if waiting_for_acceptance => {
                waiting_for_acceptance = false;
                if let Ok(id) = accepted {
                    accepted_request = Some(id.clone());
                    if let Some(signal) = pending_signal {
                        match PortcoveService::new(control_library.clone())?.request_cancellation(&id) {
                            Ok(_) => {
                                cancellation_requested = true;
                                pending_signal = None;
                            }
                            Err(error) if error.code == ErrorCode::Conflict => {
                                pending_signal = Some(signal);
                            }
                            Err(error) => eprintln!("Portcove warning: {error}"),
                        }
                    }
                }
            }
            started = &mut started_receiver, if waiting_for_child => {
                waiting_for_child = false;
                if let Ok(pid) = started {
                    child_pid = Some(pid);
                    if let Some(signal) = pending_signal.take()
                        && let Err(error) = forward_launch_signal(pid, signal)
                    {
                        eprintln!("Portcove warning: {error}");
                    }
                }
            }
            signal = next_launch_signal() => {
                let signal = signal.map_err(PortcoveError::from)?;
                if let Some(pid) = child_pid {
                    if let Err(error) = forward_launch_signal(pid, signal) {
                        eprintln!("Portcove warning: {error}");
                    }
                } else if !cancellation_requested {
                    pending_signal = Some(signal);
                    if let Some(id) = &accepted_request {
                        match PortcoveService::new(control_library.clone())?.request_cancellation(id) {
                            Ok(_) => {
                                cancellation_requested = true;
                                pending_signal = None;
                            }
                            Err(error) if error.code == ErrorCode::Conflict => {}
                            Err(error) => eprintln!("Portcove warning: {error}"),
                        }
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
async fn next_launch_signal() -> std::io::Result<LaunchSignal> {
    tokio::signal::ctrl_c().await?;
    Ok(LaunchSignal::Interrupt)
}

#[cfg(unix)]
async fn next_launch_signal() -> std::io::Result<LaunchSignal> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    tokio::select! {
        _ = interrupt.recv() => Ok(LaunchSignal::Interrupt),
        _ = terminate.recv() => Ok(LaunchSignal::Terminate),
    }
}

fn normalize_process_exit(code: Option<i32>) -> u8 {
    match code {
        Some(code @ 0..=255) => code as u8,
        Some(_) => 1,
        None => 125,
    }
}

fn open_cli_directory(path: &std::path::Path) -> Result<()> {
    #[cfg(target_os = "windows")]
    let program = "explorer.exe";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(target_os = "linux")]
    let program = "xdg-open";
    ChildProcessPolicy::native_command(ChildProcessClass::HostIntegration, program)?
        .arg(path)
        .spawn()
        .map_err(|error| {
            PortcoveError::state(format!(
                "couldn't open Portcove's game-file folder with the system file manager: {error}"
            ))
        })?;
    Ok(())
}

fn progress_renderer(
    mode: OutputMode,
    catalog: &portcove_core::Catalog,
) -> impl FnMut(OperationEvent) + '_ {
    let mut human_progress = HumanProgress::with_catalog(io::stderr().is_terminal(), catalog);
    move |event| match mode {
        OutputMode::Jsonl => println!(
            "{}",
            serde_json::to_string(&event).expect("operation event is serializable")
        ),
        OutputMode::Human => eprint!("{}", human_progress.render(&event)),
        OutputMode::Json => {}
    }
}

fn render_success<T>(mode: OutputMode, command: &str, data: T) -> Result<()>
where
    T: Serialize + JsonSchema,
{
    render_success_with(mode, command, data, human::document)
}

/// Launcher apps to copy: every app ready to review, or exactly those named.
/// Returns the items and, for the default selection, apps left out because they
/// would repeat a folder or game already in the batch.
fn launcher_batch_items(
    inventory: &portcove_core::LauncherLibraryInventory,
    names: &[String],
) -> Result<(Vec<portcove_core::AdoptionBatchItem>, Vec<String>)> {
    let item = |entry: &portcove_core::LauncherLibraryEntry| {
        entry
            .install_path
            .clone()
            .zip(entry.adopt_port_id.clone())
            .map(|(source, port_id)| portcove_core::AdoptionBatchItem { source, port_id })
    };
    if names.is_empty() {
        let mut items = Vec::new();
        let mut left_out = Vec::new();
        let mut ports = std::collections::BTreeSet::new();
        let mut folders = std::collections::BTreeSet::new();
        for entry in &inventory.entries {
            let Some(candidate) = item(entry) else {
                continue;
            };
            let label = if entry.name.trim().is_empty() {
                entry.folder_name.clone()
            } else {
                entry.name.clone()
            };
            // Compare with what this batch already takes, not with every earlier
            // entry: an unmatched earlier entry for the same folder takes nothing.
            let folder = if cfg!(any(windows, target_os = "macos")) {
                candidate.source.to_string_lossy().to_lowercase()
            } else {
                candidate.source.to_string_lossy().into_owned()
            };
            if ports.contains(&candidate.port_id) || folders.contains(&folder) {
                left_out.push(label);
            } else {
                ports.insert(candidate.port_id.clone());
                folders.insert(folder);
                items.push(candidate);
            }
        }
        if items.is_empty() {
            return Err(PortcoveError::not_found(
                "no app in this launcher library is ready to review; run launcher-library inspect for details",
            ));
        }
        return Ok((items, left_out));
    }
    let items = names
        .iter()
        .map(|name| {
            let matches = inventory
                .entries
                .iter()
                .filter(|entry| {
                    entry.status != portcove_core::LauncherEntryStatus::Duplicate
                        && (entry.name.eq_ignore_ascii_case(name)
                            || entry.folder_name.eq_ignore_ascii_case(name))
                })
                .collect::<Vec<_>>();
            match matches.as_slice() {
                [entry] => item(entry).ok_or_else(|| {
                    PortcoveError::conflict(format!(
                        "{name} is not ready to review ({}); run launcher-library inspect for details",
                        serde_json::to_value(entry.status)
                            .ok()
                            .and_then(|value| value.as_str().map(str::to_owned))
                            .unwrap_or_default()
                    ))
                }),
                [] => Err(PortcoveError::not_found(format!(
                    "no app named {name} is in this launcher library"
                ))),
                _ => Err(PortcoveError::conflict(format!(
                    "more than one app is named {name}; use its folder name"
                ))),
            }
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((items, Vec::new()))
}

fn response_schema_version(command: &str) -> u32 {
    // The release inspector decodes a fixed envelope for this report.
    if command == catalog::DEFINITION_PUBLICATION_INSPECTION_COMMAND {
        catalog::DEFINITION_PUBLICATION_INSPECTION_RESPONSE_SCHEMA
    } else {
        API_SCHEMA_VERSION
    }
}

fn render_read_success<T, F>(mode: OutputMode, command: &str, data: T, renderer: F) -> Result<()>
where
    T: Serialize + JsonSchema,
    F: FnOnce(&T) -> String,
{
    render_success_with(mode, command, data, |data| Ok(renderer(data)))
}

fn render_success_with<T, F>(mode: OutputMode, command: &str, data: T, renderer: F) -> Result<()>
where
    T: Serialize + JsonSchema,
    F: FnOnce(&T) -> serde_json::Result<String>,
{
    match mode {
        OutputMode::Human => println!("{}", renderer(&data)?),
        OutputMode::Json => println!(
            "{}",
            serde_json::to_string(&ApiResponse {
                schema_version: response_schema_version(command),
                ok: true,
                command: command.into(),
                data: Some(data),
                error: None,
            })?
        ),
        OutputMode::Jsonl => println!(
            "{}",
            serde_json::to_string(&serde_json::json!({
                "schema_version": response_schema_version(command), "type": "result", "ok": true,
                "command": command, "data": data
            }))?
        ),
    }
    Ok(())
}

fn render_error(mode: OutputMode, command: &str, error: &PortcoveError, technical_details: bool) {
    match mode {
        OutputMode::Human => eprintln!(
            "{}",
            human_adapters::error(command, error, technical_details)
        ),
        OutputMode::Json => println!(
            "{}",
            serde_json::to_string(&ApiResponse::<serde_json::Value> {
                schema_version: response_schema_version(command),
                ok: false,
                command: command.into(),
                data: None,
                error: Some(api_error(error)),
            })
            .unwrap_or_else(|_| "{\"ok\":false}".into())
        ),
        OutputMode::Jsonl => println!("{}", jsonl_error_line(command, error)),
    }
}

fn jsonl_error_line(command: &str, error: &PortcoveError) -> String {
    serde_json::to_string(&serde_json::json!({
        "schema_version": response_schema_version(command), "type": "result", "ok": false,
        "command": command, "error": api_error(error)
    }))
    .unwrap_or_else(|_| "{\"ok\":false}".into())
}

fn api_error(error: &PortcoveError) -> ApiError {
    error.report()
}

fn require_confirmation(prompt: &str, yes: bool, non_interactive: bool) -> Result<()> {
    if confirmation(prompt, yes, non_interactive)? {
        Ok(())
    } else {
        Err(PortcoveError::usage("operation cancelled"))
    }
}

fn execute_artwork(
    service: &PortcoveService,
    command: ArtworkCommand,
    mode: OutputMode,
    non_interactive: bool,
) -> Result<()> {
    let name = command.name();
    match command {
        ArtworkCommand::Handoff { port_id, role } => render_read_success(
            mode,
            name,
            service.destination_artwork(&port_id, role.into())?,
            |result| human_adapters::artwork_handoff(result, service.catalog()),
        ),
        ArtworkCommand::HandoffBytes {
            port_id,
            role,
            expected_library_id,
            expected_revision,
            expected_asset_sha256,
        } => render_read_success(
            mode,
            name,
            service.destination_artwork_bytes(
                &port_id,
                role.into(),
                &expected_library_id,
                expected_revision,
                &expected_asset_sha256,
            )?,
            |result| human_adapters::artwork_bytes(result, service.catalog()),
        ),
        ArtworkCommand::Show { port_id, slot } => render_read_success(
            mode,
            name,
            service.artwork(&port_id, slot.into())?,
            |result| human_adapters::artwork_state(result, service.catalog()),
        ),
        ArtworkCommand::Import {
            port_id,
            path,
            slot,
            expected_revision,
        } => {
            let slot = slot.into();
            let revision = match expected_revision {
                Some(value) => value,
                None => service.artwork(&port_id, slot)?.choice.revision,
            };
            render_read_success(
                mode,
                name,
                service.import_artwork(&port_id, slot, &path, revision)?,
                |result| human_adapters::artwork_state(result, service.catalog()),
            )
        }
        ArtworkCommand::Reset {
            port_id,
            slot,
            expected_revision,
        } => {
            let slot = slot.into();
            let revision = match expected_revision {
                Some(value) => value,
                None => service.artwork(&port_id, slot)?.choice.revision,
            };
            render_read_success(
                mode,
                name,
                service.reset_artwork(&port_id, slot, revision)?,
                |result| human_adapters::artwork_state(result, service.catalog()),
            )
        }
        ArtworkCommand::Suppress {
            port_id,
            slot,
            expected_revision,
        } => render_read_success(
            mode,
            name,
            service.suppress_artwork(&port_id, slot.into(), expected_revision)?,
            |result| human_adapters::artwork_state(result, service.catalog()),
        ),
        ArtworkCommand::Unhide {
            port_id,
            slot,
            expected_revision,
        } => render_read_success(
            mode,
            name,
            service.unhide_artwork(&port_id, slot.into(), expected_revision)?,
            |result| human_adapters::artwork_state(result, service.catalog()),
        ),
        ArtworkCommand::ClearCache => {
            render_read_success(mode, name, service.clear_artwork_cache()?, |result| {
                format!(
                    "Artwork cache cleared: {} files, {}. Local originals remain in place.",
                    result.removed_files,
                    human::format_bytes(result.removed_bytes)
                )
            })
        }
        ArtworkCommand::Steamgriddb { .. } => Err(PortcoveError::state(
            "SteamGridDB commands are dispatched before local artwork commands",
        )),
        ArtworkCommand::Unused => {
            render_read_success(mode, name, service.unused_local_artwork()?, |assets| {
                human_adapters::unused_artwork(assets)
            })
        }
        ArtworkCommand::RemoveUnused { asset_sha256, yes } => {
            require_confirmation(
                "Remove this unused managed local image? The original file outside the library is retained.",
                yes,
                non_interactive,
            )?;
            service.remove_unused_local_artwork(&asset_sha256)?;
            render_read_success(
                mode,
                name,
                serde_json::json!({"removed":true,"asset_sha256":asset_sha256}),
                |_| {
                    format!(
                        "Unused local artwork removed\nSHA-256: {}\nThe original file outside the library remains in place.",
                        human::clean(&asset_sha256)
                    )
                },
            )
        }
    }
}

fn confirmation(prompt: &str, yes: bool, non_interactive: bool) -> Result<bool> {
    if yes {
        return Ok(true);
    }
    if non_interactive {
        return Err(PortcoveError::usage("confirmation required; pass --yes"));
    }
    write_confirmation_prompt(&mut io::stderr().lock(), prompt)?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().eq_ignore_ascii_case("y") || answer.trim().eq_ignore_ascii_case("yes"))
}

fn write_confirmation_prompt(output: &mut impl Write, prompt: &str) -> Result<()> {
    write!(output, "{} [y/N] ", human::clean(prompt))?;
    output.flush()?;
    Ok(())
}

fn render_backup_cancellation(mode: OutputMode, command: &str, label: &str) -> Result<()> {
    if mode == OutputMode::Human {
        println!("{label} cancelled. No changes were made.");
        Ok(())
    } else {
        render_success(
            mode,
            command,
            serde_json::json!({ "cancelled": true, "changed": false }),
        )
    }
}

fn exit_code(error: &PortcoveError) -> u8 {
    match error.code {
        ErrorCode::Usage => 2,
        ErrorCode::Unsupported => 3,
        ErrorCode::NotFound => 4,
        ErrorCode::SourceInvalid => 5,
        ErrorCode::Network => 10,
        ErrorCode::Verification => 11,
        ErrorCode::Install => 12,
        ErrorCode::State => 13,
        ErrorCode::Conflict => 14,
        ErrorCode::Launch => 125,
        ErrorCode::Cancelled => 130,
    }
}

/// Human shadow verdict; a compatible verdict against an unreviewed baseline
/// says so, because it is not evidence of review.
fn shape_verdict_text(
    verdict: &portcove_core::ShapeVerdict,
    provenance: portcove_core::ShapeProvenance,
) -> String {
    match (verdict, provenance) {
        (
            portcove_core::ShapeVerdict::Compatible { .. },
            portcove_core::ShapeProvenance::Unreviewed,
        ) => "compatible (unreviewed baseline)".to_owned(),
        _ => verdict.label().to_owned(),
    }
}

fn command_name(command: &Commands) -> &'static str {
    match command {
        Commands::Setup { command } => command.name(),
        Commands::Profile { command } => command.name(),
        Commands::Auth { command } => match command {
            AuthCommand::Status => "auth.status",
            AuthCommand::Login => "auth.login",
            AuthCommand::SetToken { .. } => "auth.set-token",
            AuthCommand::Logout => "auth.logout",
        },
        Commands::Backup { command } => match command {
            BackupCommand::GhostshipLegacyPlan { .. } => "backup.ghostship-legacy-plan",
            BackupCommand::GhostshipLegacyRecover { .. } => "backup.ghostship-legacy-recover",
            BackupCommand::Create { .. } => "backup.create",
            BackupCommand::List { .. } => "backup.list",
            BackupCommand::Delete { .. } => "backup.delete",
            BackupCommand::Restore { .. } => "backup.restore",
        },
        Commands::GameSettings { command } => game_settings::name(command),
        Commands::Saves { command } => saves::name(command),
        Commands::Catalog { command } => command.name(),
        Commands::Source { command } => match command {
            SourceCommand::Add { .. } => "source.add",
            SourceCommand::Discover(_) => "source.discover",
            SourceCommand::Inbox { command } => match command {
                SourceInboxCommand::Path { .. } => "source.inbox.path",
                SourceInboxCommand::Open { .. } => "source.inbox.open",
                SourceInboxCommand::Scan(_) => "source.inbox.scan",
                SourceInboxCommand::Import { .. } => "source.inbox.import",
            },
            SourceCommand::Roots { command } => match command {
                GameFileRootCommand::List => "source.roots.list",
                GameFileRootCommand::Scan(_) => "source.roots.scan",
                GameFileRootCommand::Snapshot => "source.roots.snapshot",
                GameFileRootCommand::Matches(_) => "source.roots.matches",
                GameFileRootCommand::Profiles { .. } => "source.roots.profiles",
                GameFileRootCommand::Stores { .. } => "source.roots.stores",
                GameFileRootCommand::Add { .. } => "source.roots.add",
                GameFileRootCommand::Relink { .. } => "source.roots.relink",
                GameFileRootCommand::Remove { .. } => "source.roots.remove",
            },
            SourceCommand::Relink { .. } => "source.relink",
            SourceCommand::List => "source.list",
            SourceCommand::Inspect { .. } => "source.inspect",
            SourceCommand::Reuse { .. } => "source.reuse",
            SourceCommand::Query(_) => "source.query",
            SourceCommand::Verify(_) => "source.verify",
            SourceCommand::Remove { .. } => "source.remove",
        },
        Commands::Artwork { command } => command.name(),
        Commands::Tool { command } => match command {
            ToolCommand::List => "tool.list",
            ToolCommand::SetPath { .. } => "tool.set-path",
            ToolCommand::ClearPath { .. } => "tool.clear-path",
        },
        Commands::Dat { command } => match command {
            DatCommand::List => "dat.list",
            DatCommand::Add { .. } => "dat.add",
            DatCommand::Remove { .. } => "dat.remove",
        },
        Commands::PortCapabilities { .. } => "port-capabilities",
        Commands::PortCapabilitiesBatch { .. } => "port-capabilities-batch",
        Commands::Status { .. } => "status",
        Commands::Activity {
            command: Some(ActivityCommand::Log { .. }),
            ..
        } => "activity.log",
        Commands::Activity { .. } => "activity",
        Commands::Cancel { .. } => "cancel",
        Commands::Games { command } => match command {
            GamesCommand::List => "games.list",
            GamesCommand::Add { .. } => "games.add",
            GamesCommand::Remove { .. } => "games.remove",
            GamesCommand::BatchPlan { .. } => "games.batch-plan",
            GamesCommand::BatchRun { .. } => "games.batch-run",
            GamesCommand::BatchResume { .. } => "games.batch-resume",
            GamesCommand::BatchCancel { .. } => "games.batch-cancel",
            GamesCommand::BatchShow { .. } => "games.batch-show",
            GamesCommand::Intent { .. } => "games.intent",
            GamesCommand::Intents => "games.intents",
            GamesCommand::Notices { .. } => "games.notices",
            GamesCommand::IntentsAcknowledge { .. } => "games.intents-acknowledge",
            GamesCommand::SetupReady => "games.setup-ready",
            GamesCommand::FolderSetup { .. } => "games.folder-setup",
            GamesCommand::FolderSetupChoose { .. } => "games.folder-setup-choose",
            GamesCommand::FolderSetupCopy { .. } => "games.folder-setup-copy",
            GamesCommand::FolderSetups => "games.folder-setups",
        },
        Commands::Launch { command } => match command {
            LaunchCommand::Show { .. } => "launch.show",
            LaunchCommand::Recover { .. } => "launch.recover",
        },
        Commands::External { command } => match command {
            ExternalCommand::ManagedPreview { .. } => "external.managed-preview",
            ExternalCommand::ChangeToManaged { .. } => "external.change-to-managed",
            ExternalCommand::SelectRelinkPreview { .. } => "external.select-relink-preview",
            ExternalCommand::SelectRelink { .. } => "external.select-relink",
            ExternalCommand::Preview { .. } => "external.preview",
            ExternalCommand::SelectPreview { .. } => "external.select-preview",
            ExternalCommand::Select { .. } => "external.select",
            ExternalCommand::SelectProjectPreview { .. } => "external.select-project-preview",
            ExternalCommand::SelectProject { .. } => "external.select-project",
            ExternalCommand::RemovalPreview { .. } => "external.removal-preview",
            ExternalCommand::Register { .. } => "external.register",
            ExternalCommand::RelinkPreview { .. } => "external.relink-preview",
            ExternalCommand::Relink { .. } => "external.relink",
            ExternalCommand::Remove { .. } => "external.remove",
        },
        Commands::Storage => "storage",
        Commands::Library { command } => library_command_name(command),
        Commands::Doctor => "doctor",
        Commands::About => "about",
        Commands::Plan { .. } => "plan",
        Commands::Installation { command } => match command {
            InstallationCommand::Runtimes { .. } => "installation.runtimes",
            InstallationCommand::Retained { .. } => "installation.retained",
            InstallationCommand::PackageShape { .. } => "installation.package-shape",
            InstallationCommand::Reference { .. } => "installation.reference",
            InstallationCommand::ReferencePlan { .. } => "installation.reference-plan",
            InstallationCommand::ReferenceBind { .. } => "installation.reference-bind",
            InstallationCommand::ReferenceRemovalPlan { .. } => {
                "installation.reference-removal-plan"
            }
            InstallationCommand::ReferenceRemove { .. } => "installation.reference-remove",
            InstallationCommand::ReferenceRetirePlan { .. } => "installation.reference-retire-plan",
            InstallationCommand::ReferenceRetire { .. } => "installation.reference-retire",
            InstallationCommand::Generations { .. } => "installation.generations",
            InstallationCommand::ReclaimPlan { .. } => "installation.reclaim-plan",
            InstallationCommand::Reclaim { .. } => "installation.reclaim",
            InstallationCommand::ReclaimAbandon { .. } => "installation.reclaim-abandon",
            InstallationCommand::Plan { .. } => "installation.plan",
            InstallationCommand::Run { .. } => "installation.run",
            #[cfg(feature = "qualification-fixtures")]
            InstallationCommand::QualificationUpdatePlan { .. } => {
                "installation.qualification-update-plan"
            }
            #[cfg(feature = "qualification-fixtures")]
            InstallationCommand::QualificationUpdateRun { .. } => {
                "installation.qualification-update-run"
            }
        },
        Commands::Preparation {
            command: PreparationCommand::Plan { .. },
        } => "preparation.plan",
        Commands::Preparation {
            command: PreparationCommand::Run { .. },
        } => "preparation.run",
        Commands::Preparation {
            command: PreparationCommand::CleanupPlan { .. },
        } => "preparation.cleanup-plan",
        Commands::Preparation {
            command: PreparationCommand::Cleanup { .. },
        } => "preparation.cleanup",
        Commands::Paths { .. } => "paths",
        Commands::Output { command } => match command {
            OutputCommand::Show { .. } => "output.show",
            OutputCommand::Preview { .. } => "output.preview",
            OutputCommand::Set { .. } => "output.set",
            OutputCommand::Reset { .. } => "output.reset",
            OutputCommand::Move { .. } => "output.move",
        },
        Commands::Check(_) => "check",
        Commands::Reconcile(_) => "reconcile",
        Commands::Install(_) => "install",
        Commands::Adopt(_) => "adopt",
        Commands::LauncherLibrary {
            command: LauncherLibraryCommand::Inspect { .. },
        } => "launcher-library.inspect",
        Commands::LauncherLibrary {
            command: LauncherLibraryCommand::Adopt { .. },
        } => "launcher-library.adopt",
        Commands::Ensure(_) => "ensure",
        Commands::Update(_) => "update",
        Commands::Verify { .. } => "verify",
        Commands::Activate { .. } => "activate",
        Commands::Rollback { .. } => "rollback",
        Commands::RemovePreview { .. } => "remove.preview",
        Commands::Remove { .. } => "remove",
        Commands::Channel { command } => match command {
            ChannelCommand::Set { .. } => "channel.set",
            ChannelCommand::ReviewExact { .. } => "channel.review-exact",
            ChannelCommand::Pin { .. } => "channel.pin",
            ChannelCommand::Follow { .. } => "channel.follow",
        },
        Commands::Policy { .. } => "policy.set",
        Commands::Exec(_) => "exec",
        Commands::Capabilities => "capabilities",
        Commands::Schema { .. } => "schema.export",
    }
}

/// Parses one reviewed `PORT_ID=PLAN_SHA256` batch item; Core validates the digest.
fn parse_batch_item(value: &str) -> Result<portcove_core::InstallBatchRequestItem> {
    let (port_id, digest) = value.split_once('=').ok_or_else(|| {
        PortcoveError::usage("write each batch item as PORT_ID=PLAN_SHA256 from `games batch-plan`")
    })?;
    Ok(portcove_core::InstallBatchRequestItem {
        port_id: port_id.to_owned(),
        expected_plan_sha256: digest.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn cancellation_keeps_the_machine_error_code_and_exit_status() {
        let error = portcove_core::PortcoveError::new(
            portcove_core::ErrorCode::Cancelled,
            "Operation cancelled",
        );
        assert_eq!(super::exit_code(&error), 130);
        let line = super::jsonl_error_line("source.discover", &error);
        let row: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(row["schema_version"], portcove_core::API_SCHEMA_VERSION);
        assert_eq!(row["type"], "result");
        assert_eq!(row["ok"], false);
        assert_eq!(row["command"], "source.discover");
        assert_eq!(row["error"]["code"], "cancelled");
    }

    fn launcher_inventory(entries: serde_json::Value) -> portcove_core::LauncherLibraryInventory {
        serde_json::from_value(serde_json::json!({
            "launcher": "quiver",
            "format_revision": "r",
            "data_root": "/d",
            "library_file": "/d/apps.json",
            "legacy_library_file": false,
            "apps_root": "/a",
            "apps_root_origin": "default",
            "entries": entries,
            "skipped_entries": [],
            "original_will_be_modified": false,
            "inventory_sha256": "0",
        }))
        .unwrap()
    }

    fn launcher_entry(
        name: &str,
        folder: &str,
        status: &str,
        port: Option<&str>,
        shares: Option<usize>,
    ) -> serde_json::Value {
        serde_json::json!({
            "index": 0, "name": name, "repository_source": "github", "repository": "o/r",
            "folder_name": folder, "install_path": format!("/a/{folder}"),
            "explicit_install_path": false, "status": status,
            "candidate_port_ids": [], "detected_port_ids": [], "user_data_paths": [],
            "hints": {"preferred_version": null, "installed_version_label": null, "selected_executable": null},
            "mods": null, "explanation": "", "adopt_port_id": port,
            "shares_folder_with": shares, "not_carried_over": [],
        })
    }

    #[test]
    fn default_launcher_batch_leaves_out_only_real_repeats() {
        let inventory = launcher_inventory(serde_json::json!([
            launcher_entry("Fork", "Game", "not-in-catalog", None, None),
            // Shares a folder with an unmatched entry: still taken.
            launcher_entry("Game", "Game", "ready-to-review", Some("game"), Some(0)),
            launcher_entry("Nightly", "Nightly", "ready-to-review", Some("game"), None),
            launcher_entry("Other", "Other", "ready-to-review", Some("other"), None),
        ]));
        let (items, left_out) = super::launcher_batch_items(&inventory, &[]).unwrap();
        assert_eq!(
            items
                .iter()
                .map(|item| item.port_id.as_str())
                .collect::<Vec<_>>(),
            ["game", "other"]
        );
        assert_eq!(left_out, ["Nightly"]);
    }

    #[test]
    fn named_launcher_apps_ignore_duplicates_and_refuse_unready_or_unknown() {
        let inventory = launcher_inventory(serde_json::json!([
            launcher_entry("Game", "Game", "ready-to-review", Some("game"), None),
            launcher_entry("Game", "Game", "duplicate", None, None),
            launcher_entry("Gone", "Gone", "not-installed", None, None),
        ]));
        let (items, left_out) =
            super::launcher_batch_items(&inventory, &["game".to_owned()]).unwrap();
        assert_eq!(items.len(), 1);
        assert!(left_out.is_empty());
        assert!(super::launcher_batch_items(&inventory, &["Gone".to_owned()]).is_err());
        assert!(super::launcher_batch_items(&inventory, &["Nope".to_owned()]).is_err());
    }

    use super::parse_batch_item;

    #[test]
    fn batch_items_need_a_port_and_digest_pair() {
        let item = parse_batch_item("zelda64-recomp=abc").unwrap();
        assert_eq!(
            (item.port_id.as_str(), item.expected_plan_sha256.as_str()),
            ("zelda64-recomp", "abc")
        );
        assert!(parse_batch_item("zelda64-recomp").is_err());
    }

    #[test]
    fn stderr_verbosity_keeps_existing_levels_and_excludes_host_observations() {
        use tracing_subscriber::{Layer, layer::SubscriberExt};

        for verbosity in [0, 1, 2] {
            let output = tempfile::NamedTempFile::new().unwrap();
            let writer = output.as_file().try_clone().unwrap();
            let subscriber = tracing_subscriber::registry().with(
                tracing_subscriber::fmt::layer()
                    .without_time()
                    .with_ansi(false)
                    .with_writer(move || writer.try_clone().unwrap())
                    .with_filter(super::stderr_diagnostic_filter(verbosity)),
            );
            tracing::subscriber::with_default(subscriber, || {
                tracing::warn!(target: "portcove_core", "existing application warning");
                tracing::info!(target: "portcove_core", "existing application info");
                tracing::debug!(target: "portcove_core", "existing application debug");
                tracing::warn!(target: "owned_dependency", "existing dependency warning");
                tracing::info!(target: "owned_dependency", "existing dependency info");
                tracing::debug!(target: "owned_dependency", "existing dependency debug");
                tracing::info!(target: "portcove_cli::host_diagnostics", "file-only CLI stage");
                tracing::info!(target: "portcove_core::host_diagnostics", "file-only Core stage");
            });
            let text = std::fs::read_to_string(output.path()).unwrap();
            for owner in ["application", "dependency"] {
                assert!(text.contains(&format!("existing {owner} warning")));
                assert_eq!(
                    text.contains(&format!("existing {owner} info")),
                    verbosity >= 1
                );
                assert_eq!(
                    text.contains(&format!("existing {owner} debug")),
                    verbosity >= 2
                );
            }
            assert!(!text.contains("file-only"));
        }
    }

    #[test]
    fn consent_prompt_keeps_external_paths_on_one_control_safe_line() {
        let mut output = Vec::new();
        super::write_confirmation_prompt(
            &mut output,
            "Change Game (game-id) from /owned/日本語\r\nProceed?\u{1b}[2J to /owned/new\tlocation? External files stay in place.",
        )
        .unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(!text.chars().any(char::is_control), "{text:?}");
        assert!(text.contains("Game (game-id)"));
        assert!(text.contains("/owned/日本語"));
        assert!(text.contains("/owned/new location"));
        assert!(text.contains("External files stay in place."));
        assert_eq!(text.matches("[y/N]").count(), 1);
        assert!(text.ends_with(" [y/N] "));
    }

    #[test]
    fn definition_authority_requires_reviewed_explicit_apply_and_has_no_root_input() {
        let review = Cli::try_parse_from(["portcove", "catalog", "definition-authority"]).unwrap();
        assert!(super::command_is_observation(&review.command));
        assert_eq!(
            super::command_name(&review.command),
            "catalog.definition-authority"
        );
        assert!(
            portcove_core::CapabilityDocument::current()
                .commands
                .iter()
                .any(|name| name == "catalog.definition-authority")
        );
        for flags in [
            vec!["--apply"],
            vec!["--expected-plan", "abc"],
            vec!["--yes"],
            vec!["--file", "root.json"],
            vec!["--url", "https://example.com/root.json"],
            vec!["--root", "root.json"],
            vec!["--public-key", "abc"],
        ] {
            assert!(
                Cli::try_parse_from(
                    [vec!["portcove", "catalog", "definition-authority"], flags].concat()
                )
                .is_err()
            );
        }
        let apply = Cli::try_parse_from([
            "portcove",
            "catalog",
            "definition-authority",
            "--apply",
            "--expected-plan",
            &"0".repeat(64),
            "--yes",
        ])
        .unwrap();
        assert!(!super::command_is_observation(&apply.command));
    }

    #[cfg(feature = "qualification-fixtures")]
    fn qualification_proxy_cli() -> Cli {
        Cli::try_parse_from([
            "portcove",
            "--library",
            "owned-library",
            "--qualification-provider-library",
            "owned-library",
            "--qualification-provider-origin",
            "http://127.0.0.1:8123",
            "status",
        ])
        .unwrap()
    }

    #[cfg(feature = "qualification-fixtures")]
    #[test]
    fn qualification_proxy_environment_is_fail_closed_and_redacted() {
        let cli = qualification_proxy_cli();
        for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
            for spelling in [
                name.to_owned(),
                name.to_ascii_lowercase(),
                name.to_ascii_lowercase().replacen('p', "P", 1),
            ] {
                let environment = [
                    (
                        std::ffi::OsString::from(spelling),
                        std::ffi::OsString::from("inert-private-proxy-value"),
                    ),
                    ("NO_PROXY".into(), "*".into()),
                ];
                let error =
                    super::require_qualification_proxy_free_environment(&cli, environment.clone())
                        .unwrap_err();
                assert_eq!(error.code, portcove_core::ErrorCode::Usage);
                assert_eq!(
                    error.message,
                    "qualification provider refuses proxy environment"
                );
                assert!(error.details.is_empty());
                assert!(!error.to_string().contains("inert-private-proxy-value"));
                assert_eq!(environment[0].1, "inert-private-proxy-value");
            }
        }
    }

    #[cfg(feature = "qualification-fixtures")]
    #[test]
    fn qualification_proxy_environment_allows_unset_empty_and_ordinary_invocations() {
        let cli = qualification_proxy_cli();
        super::require_qualification_proxy_free_environment(&cli, []).unwrap();
        super::require_qualification_proxy_free_environment(
            &cli,
            [
                ("HTTP_PROXY".into(), "".into()),
                ("https_proxy".into(), "".into()),
                ("ALL_PROXY".into(), "".into()),
                ("NO_PROXY".into(), "*".into()),
            ],
        )
        .unwrap();
        let ordinary = Cli::try_parse_from(["portcove", "status"]).unwrap();
        super::require_qualification_proxy_free_environment(
            &ordinary,
            [("HTTP_PROXY".into(), "inert-private-proxy-value".into())],
        )
        .unwrap();
    }

    #[cfg(all(feature = "qualification-fixtures", any(unix, windows)))]
    #[test]
    fn qualification_proxy_environment_refuses_non_unicode_nonempty_values() {
        #[cfg(unix)]
        let value = {
            use std::os::unix::ffi::OsStringExt;
            std::ffi::OsString::from_vec(vec![0xff])
        };
        #[cfg(windows)]
        let value = {
            use std::os::windows::ffi::OsStringExt;
            std::ffi::OsString::from_wide(&[0xd800])
        };
        assert!(value.to_str().is_none());
        let error = super::require_qualification_proxy_free_environment(
            &qualification_proxy_cli(),
            [("ALL_PROXY".into(), value)],
        )
        .unwrap_err();
        assert_eq!(
            error.message,
            "qualification provider refuses proxy environment"
        );
        assert!(error.details.is_empty());
    }

    #[cfg(feature = "qualification-fixtures")]
    #[tokio::test]
    async fn qualification_proxy_refusal_precedes_library_open() {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path().join("library");
        let cli = Cli::try_parse_from([
            "portcove",
            "--library",
            library.to_str().unwrap(),
            "--qualification-provider-library",
            library.to_str().unwrap(),
            "--qualification-provider-origin",
            "http://127.0.0.1:8123",
            "status",
        ])
        .unwrap();
        let result = super::execute_with_qualification_environment(
            cli,
            super::OutputMode::Json,
            [("HTTP_PROXY".into(), "inert-private-proxy-value".into())],
        )
        .await;
        assert!(
            !library.exists(),
            "proxy refusal must precede library opening"
        );
        let error = result.expect_err("qualification proxy environment must refuse");
        assert_eq!(error.code, portcove_core::ErrorCode::Usage);
        assert_eq!(
            error.message,
            "qualification provider refuses proxy environment"
        );
        assert!(error.details.is_empty());
    }

    #[cfg(not(feature = "qualification-fixtures"))]
    #[test]
    fn ordinary_cli_rejects_qualification_provider_and_update_commands() {
        use clap::Parser;
        assert!(
            Cli::try_parse_from([
                "portcove",
                "--qualification-provider-origin",
                "http://127.0.0.1:8123",
                "status"
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "portcove",
                "installation",
                "qualification-update-plan",
                "fixture"
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "portcove",
                "installation",
                "qualification-update-run",
                "fixture",
                "--expected-plan",
                "abc",
                "--yes"
            ])
            .is_err()
        );
    }

    #[cfg(feature = "qualification-fixtures")]
    #[test]
    fn qualification_update_requires_explicit_provider_binding() {
        use clap::Parser;
        let unbound = Cli::try_parse_from([
            "portcove",
            "installation",
            "qualification-update-plan",
            "fixture",
        ])
        .unwrap();
        assert!(super::require_qualification_update_binding(&unbound).is_err());
        let cli = Cli::try_parse_from([
            "portcove",
            "--library",
            "owned-library",
            "--qualification-provider-library",
            "owned-library",
            "--qualification-provider-origin",
            "http://127.0.0.1:8123",
            "installation",
            "qualification-update-plan",
            "fixture",
        ])
        .unwrap();
        super::require_qualification_update_binding(&cli).unwrap();
        assert!(super::command_is_observation(&cli.command));
    }

    #[test]
    fn discovery_human_summary_uses_real_bounded_core_result_without_registering() {
        let root = tempfile::tempdir().unwrap();
        let files = root.path().join("sources");
        std::fs::create_dir(&files).unwrap();
        std::fs::write(files.join("owned-a.txt"), b"owned-a").unwrap();
        std::fs::write(files.join("owned-b.txt"), b"owned-b").unwrap();
        let library = portcove_core::Library::open(root.path().join("library")).unwrap();
        let service = portcove_core::PortcoveService::new_read_only(library).unwrap();
        let cli = Cli::try_parse_from([
            "portcove",
            "source",
            "discover",
            "--root",
            files.to_str().unwrap(),
            "--profile",
            "minish-cap-gba",
            "--max-entries",
            "1",
        ])
        .unwrap();
        let Commands::Source {
            command: SourceCommand::Discover(args),
        } = cli.command
        else {
            panic!("expected source discovery");
        };
        let report = service.discover_sources(&args.request()).unwrap();
        assert_eq!(report.entries_examined, 1);
        assert_eq!(
            report.limits_reached,
            [portcove_core::SourceDiscoveryLimit::Entries]
        );
        assert!(report.candidates.is_empty());
        assert!(service.library().sources().unwrap().is_empty());
        let before = serde_json::to_value(&report).unwrap();
        let text = super::human::source_discovery(&report, service.catalog());
        assert!(text.contains("Search was partial."));
        assert!(text.contains("No matching candidates were found in the inspected scope."));
        assert!(text.contains("No sources were registered by this search."));
        assert_eq!(serde_json::to_value(&report).unwrap(), before);
        for mode in [super::OutputMode::Json, super::OutputMode::Jsonl] {
            super::render_read_success(mode, "source.discover", report.clone(), |_| {
                panic!("machine modes must not invoke human rendering")
            })
            .unwrap();
        }
        assert!(service.library().sources().unwrap().is_empty());
        assert_eq!(
            std::fs::read(files.join("owned-a.txt")).unwrap(),
            b"owned-a"
        );
        assert_eq!(
            std::fs::read(files.join("owned-b.txt")).unwrap(),
            b"owned-b"
        );
    }

    use std::path::PathBuf;

    use super::{
        AuthCommand, BackupCommand, CapabilityDocument, CatalogCommand, ChannelArg, Cli, Commands,
        GameFileRootCommand, GameFileRootScanArgs, HumanProgress, OperationEvent,
        OperationEventKind, OutputCommand, PreparationCommand, SourceCommand,
        normalize_process_exit,
    };
    use clap::Parser;

    fn progress_event(event: OperationEventKind) -> OperationEvent {
        OperationEvent {
            schema_version: 2,
            operation_id: "operation-id".into(),
            parent_operation_id: None,
            sequence: 1,
            timestamp_ms: 0,
            operation: "install".into(),
            target: None,
            event,
        }
    }

    #[test]
    fn redirected_human_progress_uses_bounded_complete_lines() {
        let mut renderer = HumanProgress::new(false);
        let mut output = String::new();
        for event in [
            OperationEventKind::Progress {
                phase_id: None,
                unit: Some(portcove_core::ProgressUnit::Bytes),
                phase: "download".into(),
                completed: 0,
                total: Some(100),
            },
            OperationEventKind::Progress {
                phase_id: None,
                unit: Some(portcove_core::ProgressUnit::Bytes),
                phase: "download".into(),
                completed: 10,
                total: Some(100),
            },
            OperationEventKind::Progress {
                phase_id: None,
                unit: Some(portcove_core::ProgressUnit::Bytes),
                phase: "download".into(),
                completed: 100,
                total: Some(100),
            },
            OperationEventKind::Progress {
                phase_id: None,
                unit: None,
                phase: "verify".into(),
                completed: 5,
                total: Some(10),
            },
            OperationEventKind::Finished {
                result: portcove_core::OperationResult::Failed,
            },
        ] {
            output.push_str(&renderer.render(&progress_event(event)));
        }
        assert_eq!(
            output,
            "Downloading release files: started\nDownloading release files: 100 B of 100 B\nChecking file identity: started\nChecking file identity: 5 of 10 units\n"
        );
        assert!(!output.contains('\r'));
    }

    #[test]
    fn interactive_human_progress_keeps_inline_updates_but_ends_the_line() {
        let mut renderer = HumanProgress::new(true);
        let first = renderer.render(&progress_event(OperationEventKind::Progress {
            phase_id: None,
            unit: Some(portcove_core::ProgressUnit::Bytes),
            phase: "download".into(),
            completed: 10,
            total: Some(100),
        }));
        let message = renderer.render(&progress_event(OperationEventKind::Message {
            level: "info".into(),
            message: "Checking file".into(),
        }));
        let last = renderer.render(&progress_event(OperationEventKind::Finished {
            result: portcove_core::OperationResult::Succeeded,
        }));
        assert_eq!(first, "\rDownloading release files: 10 B of 100 B");
        assert_eq!(message, "\nChecking file\n");
        assert!(last.is_empty());
    }

    #[test]
    fn process_crashes_never_look_successful_to_callers() {
        assert_eq!(normalize_process_exit(Some(0)), 0);
        assert_eq!(normalize_process_exit(Some(42)), 42);
        assert_eq!(normalize_process_exit(Some(-1_073_741_819)), 1);
        assert_eq!(normalize_process_exit(Some(300)), 1);
        assert_eq!(normalize_process_exit(None), 125);
    }

    #[test]
    fn preparation_cleanup_requires_an_exact_review_fingerprint() {
        let review =
            Cli::try_parse_from(["portcove", "preparation", "cleanup-plan", "operation-id"])
                .unwrap();
        assert!(matches!(
            review.command,
            Commands::Preparation {
                command: PreparationCommand::CleanupPlan { operation_id }
            } if operation_id == "operation-id"
        ));
        assert!(
            Cli::try_parse_from(["portcove", "preparation", "cleanup", "operation-id"]).is_err()
        );
        let apply = Cli::try_parse_from([
            "portcove",
            "preparation",
            "cleanup",
            "operation-id",
            "--expected-preview",
            "reviewed",
            "--yes",
        ])
        .unwrap();
        assert_eq!(super::command_name(&apply.command), "preparation.cleanup");
    }

    #[test]
    fn exec_accepts_no_game_arguments() {
        let cli = Cli::try_parse_from(["portcove", "exec", "lighthouse"]).unwrap();
        let Commands::Exec(args) = cli.command else {
            panic!("expected exec command");
        };
        assert_eq!(args.port_id, "lighthouse");
        assert!(args.game_args.is_empty());
    }

    #[test]
    fn exec_accepts_a_one_based_disc_choice() {
        let cli = Cli::try_parse_from(["portcove", "exec", "lighthouse", "--disc", "2"]).unwrap();
        let Commands::Exec(args) = cli.command else {
            panic!("expected exec command");
        };
        assert_eq!(args.disc, Some(2));
        assert!(args.game_args.is_empty());
        assert!(Cli::try_parse_from(["portcove", "exec", "lighthouse", "--disc", "0"]).is_err());
        let default = Cli::try_parse_from(["portcove", "exec", "lighthouse"]).unwrap();
        let Commands::Exec(args) = default.command else {
            panic!("expected exec command");
        };
        assert_eq!(args.disc, None);
    }

    #[test]
    fn exec_forwards_arguments_after_the_separator() {
        let cli = Cli::try_parse_from([
            "portcove",
            "exec",
            "lighthouse",
            "--",
            "--fullscreen",
            "slot 1",
        ])
        .unwrap();
        let Commands::Exec(args) = cli.command else {
            panic!("expected exec command");
        };
        assert_eq!(args.game_args, ["--fullscreen", "slot 1"]);
    }

    #[test]
    fn token_input_is_never_a_positional_argument() {
        let cli = Cli::try_parse_from(["portcove", "auth", "set-token", "--stdin"]).unwrap();
        let Commands::Auth {
            command: AuthCommand::SetToken { stdin },
        } = cli.command
        else {
            panic!("expected auth set-token command");
        };
        assert!(stdin);
        assert!(Cli::try_parse_from(["portcove", "auth", "set-token", "secret-in-argv"]).is_err());
    }

    #[test]
    fn source_verification_accepts_one_profile_or_all() {
        let single = Cli::try_parse_from(["portcove", "source", "verify", "star-fox-64"]).unwrap();
        let Commands::Source {
            command: SourceCommand::Verify(single),
        } = single.command
        else {
            panic!("expected source verify command");
        };
        assert_eq!(single.profile_id.as_deref(), Some("star-fox-64"));
        assert!(!single.all);

        let all = Cli::try_parse_from(["portcove", "source", "verify", "--all"]).unwrap();
        let Commands::Source {
            command: SourceCommand::Verify(all),
        } = all.command
        else {
            panic!("expected source verify command");
        };
        assert!(all.profile_id.is_none());
        assert!(all.all);
        assert!(
            Cli::try_parse_from(["portcove", "source", "verify", "star-fox-64", "--all"]).is_err()
        );
    }

    #[test]
    fn game_file_root_commands_keep_the_stable_identity_explicit() {
        let cli = Cli::try_parse_from([
            "portcove",
            "source",
            "roots",
            "relink",
            "root-id",
            "replacement",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Commands::Source {
                command: SourceCommand::Roots {
                    command: GameFileRootCommand::Relink { root_id, path }
                }
            } if root_id == "root-id" && path.as_os_str() == "replacement"
        ));

        let scan = Cli::try_parse_from([
            "portcove",
            "source",
            "roots",
            "scan",
            "--max-candidates",
            "12",
        ])
        .unwrap();
        assert!(matches!(
            scan.command,
            Commands::Source {
                command: SourceCommand::Roots {
                    command: GameFileRootCommand::Scan(GameFileRootScanArgs {
                        max_candidates: Some(12),
                        ..
                    })
                }
            }
        ));
    }

    #[test]
    fn update_checks_accept_one_port_or_all() {
        let single = Cli::try_parse_from(["portcove", "check", "lighthouse"]).unwrap();
        let Commands::Check(single) = single.command else {
            panic!("expected check command");
        };
        assert_eq!(single.port_id.as_deref(), Some("lighthouse"));
        assert!(!single.all);

        let all = Cli::try_parse_from(["portcove", "check", "--all"]).unwrap();
        let Commands::Check(all) = all.command else {
            panic!("expected check command");
        };
        assert!(all.port_id.is_none());
        assert!(all.all);
        assert!(Cli::try_parse_from(["portcove", "check", "lighthouse", "--all"]).is_err());
    }

    #[test]
    fn activity_limit_is_bounded_for_automation_callers() {
        let cli = Cli::try_parse_from(["portcove", "activity", "--limit", "25"]).unwrap();
        let Commands::Activity { limit, .. } = cli.command else {
            panic!("expected activity command");
        };
        assert_eq!(limit, 25);
        assert!(Cli::try_parse_from(["portcove", "activity", "--limit", "0"]).is_err());
        assert!(Cli::try_parse_from(["portcove", "activity", "--limit", "201"]).is_err());
    }

    #[test]
    fn parsed_observation_commands_select_read_only_startup() {
        for arguments in [
            vec!["portcove", "status"],
            vec![
                "portcove",
                "artwork",
                "handoff",
                "zelda64-recomp",
                "--role",
                "portrait-cover",
            ],
            vec![
                "portcove",
                "artwork",
                "handoff-bytes",
                "zelda64-recomp",
                "--role",
                "portrait-cover",
                "--expected-library-id",
                "library",
                "--expected-revision",
                "1",
                "--expected-asset-sha256",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            ],
            vec!["portcove", "remove-preview", "zelda64-recomp"],
            vec!["portcove", "activity"],
            vec!["portcove", "doctor"],
            vec!["portcove", "auth", "status"],
            vec!["portcove", "capabilities"],
            vec!["portcove", "port-capabilities", "shipwright"],
            vec![
                "portcove",
                "port-capabilities-batch",
                "--port",
                "shipwright",
                "--port",
                "soh",
            ],
            vec!["portcove", "source", "verify", "zelda64-recomp"],
            vec!["portcove", "source", "verify", "--all"],
            vec!["portcove", "catalog", "update", "--file", "catalog.json"],
            vec![
                "portcove",
                "source",
                "inbox",
                "import",
                "zelda64-recomp",
                "source.iso",
            ],
            vec!["portcove", "catalog", "export"],
            vec!["portcove", "backup", "list", "zelda64-recomp"],
        ] {
            let cli = Cli::try_parse_from(arguments.clone()).unwrap();
            assert!(super::command_is_observation(&cli.command), "{arguments:?}");
        }
        for arguments in [
            vec!["portcove", "remove", "zelda64-recomp", "--yes"],
            vec![
                "portcove",
                "remove",
                "zelda64-recomp",
                "--yes",
                "--expected-preview",
                "abc",
            ],
            vec!["portcove", "backup", "create", "zelda64-recomp"],
            vec![
                "portcove",
                "catalog",
                "update",
                "--file",
                "catalog.json",
                "--apply",
                "--expected-plan",
                "abc",
            ],
            vec![
                "portcove",
                "source",
                "inbox",
                "import",
                "zelda64-recomp",
                "source.iso",
                "--apply",
                "--expected-plan",
                "abc",
            ],
        ] {
            let cli = Cli::try_parse_from(arguments.clone()).unwrap();
            assert!(
                !super::command_is_observation(&cli.command),
                "{arguments:?}"
            );
        }
    }

    #[test]
    fn storage_is_a_read_only_top_level_command() {
        let cli = Cli::try_parse_from(["portcove", "storage"]).unwrap();
        assert!(matches!(cli.command, Commands::Storage));
    }

    #[test]
    fn doctor_is_a_read_only_top_level_command() {
        let cli = Cli::try_parse_from(["portcove", "doctor"]).unwrap();
        assert!(matches!(cli.command, Commands::Doctor));
        assert_eq!(super::command_name(&cli.command), "doctor");
    }

    #[test]
    fn about_is_a_compact_top_level_identity_command() {
        let cli = Cli::try_parse_from(["portcove", "about"]).unwrap();
        assert!(matches!(cli.command, Commands::About));
        assert_eq!(super::command_name(&cli.command), "about");
    }

    #[test]
    fn saves_commands_require_reviewed_identities() {
        let export = Cli::try_parse_from([
            "portcove",
            "saves",
            "export",
            "shipwright",
            "--output",
            "saves.json",
            "--expected-content",
            &"a".repeat(64),
        ])
        .unwrap();
        assert_eq!(super::command_name(&export.command), "saves.export");
        assert_eq!(
            crate::startup::startup_mode(&export.command),
            crate::startup::StartupMode::Recovering
        );
        assert!(
            Cli::try_parse_from(["portcove", "saves", "export", "shipwright", "--output", "x"])
                .is_err()
        );
        let import = Cli::try_parse_from([
            "portcove",
            "saves",
            "import",
            "shipwright",
            "saves.json",
            "--replace-diverged-progress",
            "--expected-preview",
            &"b".repeat(64),
            "--yes",
        ])
        .unwrap();
        assert!(matches!(
            import.command,
            Commands::Saves {
                command: crate::args::SavesCommand::Import { ref port_id, ref choices, yes, .. }
            } if port_id == "shipwright"
                && choices.replace_diverged_progress
                && !choices.remove_local_only_saves
                && yes
        ));
        let preview = Cli::try_parse_from([
            "portcove",
            "saves",
            "import-preview",
            "shipwright",
            "saves.json",
        ])
        .unwrap();
        assert_eq!(
            crate::startup::startup_mode(&preview.command),
            crate::startup::StartupMode::ReadOnly
        );
    }

    #[test]
    fn backup_create_and_list_have_explicit_port_targets() {
        let create = Cli::try_parse_from(["portcove", "backup", "create", "lighthouse"]).unwrap();
        assert!(matches!(
            create.command,
            Commands::Backup {
                command: BackupCommand::Create { port_id }
            } if port_id == "lighthouse"
        ));
        let restore = Cli::try_parse_from([
            "portcove",
            "backup",
            "restore",
            "lighthouse",
            "3b241101-e2bb-4255-8caf-4136c566a962",
            "--yes",
        ])
        .unwrap();
        assert!(matches!(
            restore.command,
            Commands::Backup {
                command: BackupCommand::Restore { port_id, backup_id, yes }
            } if port_id == "lighthouse" && backup_id == "3b241101-e2bb-4255-8caf-4136c566a962" && yes
        ));
        let delete = Cli::try_parse_from([
            "portcove",
            "backup",
            "delete",
            "lighthouse",
            "3b241101-e2bb-4255-8caf-4136c566a962",
            "--yes",
        ])
        .unwrap();
        assert!(matches!(
            delete.command,
            Commands::Backup {
                command: BackupCommand::Delete { port_id, backup_id, yes }
            } if port_id == "lighthouse" && backup_id == "3b241101-e2bb-4255-8caf-4136c566a962" && yes
        ));
        let list = Cli::try_parse_from(["portcove", "backup", "list", "lighthouse"]).unwrap();
        assert!(matches!(
            list.command,
            Commands::Backup {
                command: BackupCommand::List { port_id }
            } if port_id == "lighthouse"
        ));
    }

    fn parsed_channel(route: &str, value: Option<&str>) -> Option<ChannelArg> {
        let mut args = vec!["portcove", route];
        if route == "channel" {
            args.push("set");
        }
        args.push("lighthouse");
        if let Some(value) = value {
            if route != "channel" {
                args.push("--channel");
            }
            args.push(value);
        }
        match Cli::try_parse_from(args).unwrap().command {
            Commands::Plan { channel, .. } => channel,
            Commands::Install(args) => args.channel,
            Commands::Ensure(args) => args.channel,
            Commands::Channel {
                command: super::ChannelCommand::Set { channel, .. },
            } => Some(channel),
            _ => panic!("expected channel consumer"),
        }
    }

    #[test]
    fn preview_and_beta_inputs_share_the_existing_channel_on_every_route() {
        for route in ["plan", "install", "ensure", "channel"] {
            for value in ["preview", "beta"] {
                let channel: portcove_core::ReleaseChannel =
                    parsed_channel(route, Some(value)).unwrap().into();
                assert_eq!(channel, portcove_core::ReleaseChannel::Beta);
                assert_eq!(channel.to_string(), "beta");
                assert_eq!(serde_json::to_value(channel).unwrap(), "beta");
            }
            for (value, expected) in [
                ("stable", portcove_core::ReleaseChannel::Stable),
                ("rolling", portcove_core::ReleaseChannel::Rolling),
            ] {
                let channel: portcove_core::ReleaseChannel =
                    parsed_channel(route, Some(value)).unwrap().into();
                assert_eq!(channel, expected);
            }
        }
    }

    #[test]
    fn channel_inputs_preserve_case_errors_and_optional_defaults() {
        for route in ["plan", "install", "ensure", "channel"] {
            for value in ["Preview", "Beta", "Stable", "Rolling", "invalid"] {
                let mut args = vec!["portcove", route];
                if route == "channel" {
                    args.push("set");
                }
                args.push("lighthouse");
                if route != "channel" {
                    args.push("--channel");
                }
                args.push(value);
                assert_eq!(
                    Cli::try_parse_from(args).unwrap_err().kind(),
                    clap::error::ErrorKind::InvalidValue
                );
            }
        }
        for route in ["plan", "install", "ensure"] {
            assert!(parsed_channel(route, None).is_none());
        }
        assert_eq!(
            Cli::try_parse_from(["portcove", "channel", "set", "lighthouse"])
                .unwrap_err()
                .kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
    }

    #[test]
    fn channel_help_prefers_preview_and_explains_the_beta_alias() {
        use clap::{CommandFactory, ValueEnum};
        for args in [
            vec!["portcove", "plan", "--help"],
            vec!["portcove", "install", "--help"],
            vec!["portcove", "ensure", "--help"],
            vec!["portcove", "channel", "set", "--help"],
        ] {
            let error = Cli::try_parse_from(args).unwrap_err();
            assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
            let help = error.to_string();
            assert!(help.contains("preview"), "{help}");
            assert!(help.contains("beta"), "{help}");
            assert!(help.contains("compatibility alias"), "{help}");
        }
        let values = <ChannelArg as clap::ValueEnum>::value_variants()
            .iter()
            .map(|value| value.to_possible_value().unwrap().get_name().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(values, ["stable", "preview", "rolling"]);
        Cli::command().debug_assert();
    }

    #[test]
    fn output_controls_are_single_port_and_review_bound() {
        let output = PathBuf::from("Games").join("Lighthouse");
        let output_argument = output.to_string_lossy();
        let preview = Cli::try_parse_from([
            "portcove",
            "output",
            "preview",
            "lighthouse",
            output_argument.as_ref(),
        ])
        .unwrap();
        assert!(matches!(
            preview.command,
            Commands::Output {
                command: OutputCommand::Preview { port_id, path }
            } if port_id == "lighthouse" && path == Some(output.clone())
        ));
        assert!(
            Cli::try_parse_from([
                "portcove",
                "output",
                "set",
                "lighthouse",
                output_argument.as_ref(),
            ])
            .is_err()
        );
        let relocation = Cli::try_parse_from([
            "portcove",
            "output",
            "move",
            "lighthouse",
            output_argument.as_ref(),
        ])
        .unwrap();
        assert!(matches!(
            relocation.command,
            Commands::Output {
                command: OutputCommand::Move {
                    port_id,
                    path,
                    apply: false,
                    expected_plan: None,
                    yes: false,
                }
            } if port_id == "lighthouse" && path == output
        ));
        assert!(
            Cli::try_parse_from([
                "portcove",
                "output",
                "move",
                "lighthouse",
                output_argument.as_ref(),
                "--apply",
            ])
            .is_err()
        );
        for command in ["plan", "install", "ensure"] {
            assert!(
                Cli::try_parse_from([
                    "portcove",
                    command,
                    "lighthouse",
                    "--output-dir",
                    output_argument.as_ref(),
                ])
                .is_ok(),
                "{command}"
            );
        }
        assert!(
            Cli::try_parse_from([
                "portcove",
                "update",
                "--all",
                "--output-dir",
                output_argument.as_ref(),
            ])
            .is_err()
        );
    }

    #[test]
    fn paths_accepts_one_port_identifier() {
        let cli = Cli::try_parse_from(["portcove", "paths", "lighthouse"]).unwrap();
        let Commands::Paths { port_id } = cli.command else {
            panic!("expected paths command");
        };
        assert_eq!(port_id, "lighthouse");
    }

    #[test]
    fn catalog_export_is_available_to_machine_consumers() {
        let cli = Cli::try_parse_from(["portcove", "catalog", "export"]).unwrap();
        assert!(matches!(
            cli.command,
            Commands::Catalog {
                command: CatalogCommand::Export { .. }
            }
        ));
    }

    #[test]
    fn external_review_routes_preserve_caller_identity_and_observation_boundary() {
        let preview = Cli::try_parse_from([
            "portcove",
            "external",
            "removal-preview",
            "wave-race-64-recomp",
        ])
        .unwrap();
        assert!(super::command_is_observation(&preview.command));
        assert_eq!(
            super::command_name(&preview.command),
            "external.removal-preview"
        );
        for action in ["register", "remove"] {
            let mut arguments = vec!["portcove", "external", action, "wave-race-64-recomp"];
            if action == "register" {
                arguments.push("prepared-folder");
            }
            arguments.extend(["--expected-preview", "caller-reviewed-digest", "--yes"]);
            let command = Cli::try_parse_from(arguments).unwrap();
            assert!(!super::command_is_observation(&command.command));
            match command.command {
                super::Commands::External {
                    command:
                        super::ExternalCommand::Register {
                            expected_preview,
                            yes,
                            ..
                        }
                        | super::ExternalCommand::Remove {
                            expected_preview,
                            yes,
                            ..
                        },
                } => {
                    assert_eq!(expected_preview.as_deref(), Some("caller-reviewed-digest"));
                    assert!(yes);
                }
                _ => panic!("expected an external mutation"),
            }
        }
        let legacy = Cli::try_parse_from([
            "portcove",
            "external",
            "remove",
            "wave-race-64-recomp",
            "--yes",
        ])
        .unwrap();
        assert!(matches!(
            legacy.command,
            super::Commands::External {
                command: super::ExternalCommand::Remove {
                    expected_preview: None,
                    yes: true,
                    ..
                }
            }
        ));
    }

    #[test]
    fn catalog_proposal_inspection_is_inert_and_cannot_apply_or_establish_trust() {
        let cli = Cli::try_parse_from(["portcove", "catalog", "inspect-proposal", "proposal.json"])
            .unwrap();
        assert!(super::command_is_observation(&cli.command));
        assert_eq!(
            super::command_name(&cli.command),
            "catalog.inspect-proposal"
        );
        for flag in ["--apply", "--yes", "--expected-plan", "--public-key"] {
            assert!(
                Cli::try_parse_from([
                    "portcove",
                    "catalog",
                    "inspect-proposal",
                    "proposal.json",
                    flag
                ])
                .is_err(),
                "{flag}"
            );
        }
    }

    #[test]
    fn reviewed_installation_routes_keep_plan_read_only_and_require_exact_consent() {
        let plan = Cli::try_parse_from(["portcove", "installation", "plan", "shipwright"]).unwrap();
        assert!(super::command_is_observation(&plan.command));
        assert_eq!(super::command_name(&plan.command), "installation.plan");
        let run = Cli::try_parse_from([
            "portcove",
            "installation",
            "run",
            "shipwright",
            "--expected-plan",
            "digest",
            "--yes",
        ])
        .unwrap();
        assert!(!super::command_is_observation(&run.command));
        assert_eq!(super::command_name(&run.command), "installation.run");
        assert!(
            Cli::try_parse_from(["portcove", "installation", "run", "shipwright", "--yes"])
                .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "portcove",
                "installation",
                "run",
                "shipwright",
                "--expected-plan",
                "digest",
                "--source",
                "source.z64"
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "portcove",
                "installation",
                "plan",
                "shipwright",
                "--output-dir",
                "other"
            ])
            .is_err()
        );
    }

    #[test]
    fn nested_command_names_match_their_machine_response_names() {
        let cases = [
            (vec!["portcove", "auth", "status"], "auth.status"),
            (
                vec!["portcove", "backup", "list", "lighthouse"],
                "backup.list",
            ),
            (
                vec!["portcove", "game-settings", "list", "lighthouse"],
                "game-settings.list",
            ),
            (
                vec![
                    "portcove",
                    "game-settings",
                    "review",
                    "lighthouse",
                    "prefs",
                    "volume",
                    "--reset",
                ],
                "game-settings.review",
            ),
            (
                vec![
                    "portcove",
                    "game-settings",
                    "apply",
                    "lighthouse",
                    "prefs",
                    "volume",
                    "--reset",
                    "--expected-review",
                    "review",
                ],
                "game-settings.apply",
            ),
            (vec!["portcove", "catalog", "list"], "catalog.list"),
            (vec!["portcove", "source", "list"], "source.list"),
            (vec!["portcove", "tool", "list"], "tool.list"),
            (
                vec!["portcove", "tool", "set-path", "chdman", "chdman.exe"],
                "tool.set-path",
            ),
            (
                vec!["portcove", "tool", "clear-path", "chdman"],
                "tool.clear-path",
            ),
            (vec!["portcove", "dat", "list"], "dat.list"),
            (vec!["portcove", "dat", "add", "example.dat"], "dat.add"),
            (
                vec!["portcove", "dat", "remove", "0123456789abcdef"],
                "dat.remove",
            ),
            (
                vec!["portcove", "channel", "set", "lighthouse", "beta"],
                "channel.set",
            ),
            (
                vec![
                    "portcove",
                    "port-capabilities-batch",
                    "--port",
                    "shipwright",
                    "--port",
                    "soh",
                ],
                "port-capabilities-batch",
            ),
            (
                vec![
                    "portcove",
                    "channel",
                    "review-exact",
                    "lighthouse",
                    "v1.2.0",
                ],
                "channel.review-exact",
            ),
            (
                vec![
                    "portcove",
                    "channel",
                    "pin",
                    "lighthouse",
                    "v1.2.0",
                    "--review-sha256",
                    "review",
                ],
                "channel.pin",
            ),
            (
                vec!["portcove", "channel", "follow", "lighthouse"],
                "channel.follow",
            ),
            (
                vec!["portcove", "policy", "set", "lighthouse", "stage"],
                "policy.set",
            ),
            (vec!["portcove", "schema", "export"], "schema.export"),
        ];

        for (args, expected) in cases {
            let cli = Cli::try_parse_from(args).unwrap();
            assert_eq!(super::command_name(&cli.command), expected);
        }
    }

    #[test]
    fn capabilities_advertise_failure_isolated_batches() {
        let capabilities = CapabilityDocument::current();
        assert_eq!(capabilities.port_capability_schema, Some(1));
        assert_eq!(
            capabilities.listing_formats,
            [
                5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23
            ]
        );
        assert_eq!(
            capabilities.listing_delivery_carriers,
            [
                "json-v1",
                "gzip-base64-json-v1",
                "catalog.chunked-manifest-v1"
            ]
        );
        // The released-reader gate distinguishes this generation by its limits.
        assert_eq!(
            capabilities.listing_delivery_limits,
            Some(portcove_core::ListingDeliveryLimits {
                target_bytes: 8 * 1024 * 1024,
                decoded_bytes: 32 * 1024 * 1024,
                record_bytes: 1024 * 1024,
                definition_index_bytes: 4 * 1024 * 1024,
                element_budget_bytes: 40 * 1024 * 1024,
                listing_charge_bytes: 4_027,
                withdrawal_charge_bytes: 68,
            })
        );
        assert!(
            capabilities
                .commands
                .contains(&"port-capabilities".to_owned())
        );
        assert!(
            super::registered_command_capabilities()
                .contains(&"port-capabilities-batch".to_owned())
        );
        assert_eq!(
            capabilities.schema_version,
            portcove_core::API_SCHEMA_VERSION
        );
        for name in [
            "source.roots",
            "source.roots.scan",
            "source.roots.matches",
            "source.roots.profiles",
            "source.roots.stores",
        ] {
            assert!(capabilities.commands.iter().any(|command| command == name));
        }
        assert_eq!(
            capabilities.operation_event_schema_version,
            portcove_core::OPERATION_EVENT_SCHEMA_VERSION
        );
        assert_eq!(
            capabilities.failure_isolated_batches,
            ["check", "reconcile", "update", "source.verify"]
        );
        assert_eq!(capabilities.port_operation_locking, "per_port_fail_fast");
        assert!(capabilities.commands.contains(&"storage".to_owned()));
        assert!(capabilities.commands.contains(&"doctor".to_owned()));
        assert!(capabilities.commands.contains(&"backup".to_owned()));
        for name in [
            "artwork.steamgriddb.status",
            "artwork.steamgriddb.set-key",
            "artwork.steamgriddb.clear-key",
            "artwork.steamgriddb.search",
            "artwork.steamgriddb.candidates",
            "artwork.steamgriddb.choose",
            "artwork.steamgriddb.check-listings",
            "saves",
            "saves.export-preview",
            "saves.export",
            "saves.import-preview",
            "saves.import",
            "game-settings",
            "game-settings.list",
            "game-settings.review",
            "game-settings.apply",
        ] {
            assert!(capabilities.commands.iter().any(|command| command == name));
        }
        for name in [
            "games",
            "games.list",
            "games.add",
            "games.remove",
            "games.batch-plan",
            "games.batch-run",
            "games.batch-resume",
            "games.batch-cancel",
            "games.batch-show",
            "games.intent",
            "games.intents",
            "games.notices",
            "games.intents-acknowledge",
            "games.setup-ready",
            "games.folder-setup",
            "games.folder-setup-choose",
            "games.folder-setup-copy",
            "games.folder-setups",
        ] {
            assert!(capabilities.commands.iter().any(|command| command == name));
        }
        assert!(capabilities.commands.contains(&"artwork".to_owned()));
        assert!(capabilities.commands.contains(&"tool".to_owned()));
        assert!(capabilities.commands.contains(&"plan".to_owned()));
        assert!(capabilities.commands.contains(&"paths".to_owned()));
        assert_eq!(capabilities.raw_stream_commands, ["exec"]);
        assert_eq!(capabilities.product_version, env!("CARGO_PKG_VERSION"));
    }

    #[tokio::test]
    async fn device_login_poll_wait_is_async_and_cancellable() {
        let cancelled = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            super::wait_for_device_login_poll(std::time::Duration::from_secs(60), async { Ok(()) }),
        )
        .await
        .expect("cancellation should not wait for the polling interval")
        .unwrap();
        assert_eq!(cancelled, super::DeviceLoginWait::Cancelled);

        let poll = super::wait_for_device_login_poll(
            std::time::Duration::ZERO,
            std::future::pending::<std::io::Result<()>>(),
        )
        .await
        .unwrap();
        assert_eq!(poll, super::DeviceLoginWait::Poll);
    }

    #[test]
    fn device_prompt_identifies_github_and_preserves_machine_streams_and_data() {
        let mut login = super::GithubDeviceLogin {
            session_id: "private-device-session-canary".into(),
            user_code: "ABCD-1234\r\n\u{1b}[2J".into(),
            verification_uri: "https://github.com/login/device\t".into(),
            expires_at: 42,
            interval_seconds: 5,
        };
        let original = serde_json::to_value(&login).unwrap();
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        super::write_device_prompt(super::OutputMode::Human, &login, &mut stdout, &mut stderr)
            .unwrap();
        assert!(stderr.is_empty());
        let human = String::from_utf8(stdout).unwrap();
        assert!(human.contains("https://github.com/login/device"));
        assert!(human.contains("ABCD-1234"));
        assert!(human.contains("to sign in to GitHub."));
        assert!(human.contains("Expires: 1970-01-01T00:00:42Z"));
        assert!(!human.contains("private-device-session-canary"));
        assert!(
            !human
                .chars()
                .any(|value| value.is_control() && value != '\n')
        );
        assert_eq!(human.lines().count(), 2);

        for mode in [super::OutputMode::Json, super::OutputMode::Jsonl] {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            super::write_device_prompt(mode, &login, &mut stdout, &mut stderr).unwrap();
            if mode == super::OutputMode::Json {
                assert!(stdout.is_empty());
                assert_eq!(
                    String::from_utf8(stderr).unwrap(),
                    format!(
                        "Open {} and enter code {}\n",
                        login.verification_uri, login.user_code
                    )
                );
            } else {
                assert!(stderr.is_empty());
                let value: serde_json::Value = serde_json::from_slice(&stdout).unwrap();
                assert_eq!(value["schema_version"], portcove_core::API_SCHEMA_VERSION);
                assert_eq!(value["type"], "device_authorization");
                assert_eq!(value["data"], original);
            }
        }
        assert_eq!(serde_json::to_value(&login).unwrap(), original);
        login.expires_at = u64::MAX;
        let mut stdout = Vec::new();
        super::write_device_prompt(
            super::OutputMode::Human,
            &login,
            &mut stdout,
            &mut Vec::new(),
        )
        .unwrap();
        assert!(
            String::from_utf8(stdout)
                .unwrap()
                .contains("Unknown expiry (invalid timestamp)")
        );
    }
}
