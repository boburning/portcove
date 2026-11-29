use std::path::PathBuf;

use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};
use portcove_core::{ReleaseChannel, SourceImportMode, UpdatePolicy};
use uuid::Uuid;

use crate::{catalog::CatalogCommand, schema::SchemaContract};

/// Derive public identifiers from the parser. The named compatibility markers
/// describe existing reviewed command pairs that older clients negotiate.
pub(crate) fn registered_command_capabilities() -> Vec<String> {
    fn visit(parent: &str, command: &clap::Command, commands: &mut Vec<String>) {
        for child in command
            .get_subcommands()
            .filter(|child| !child.is_hide_set())
        {
            let name = child.get_name();
            let id = if parent.is_empty() {
                name.to_owned()
            } else {
                format!("{parent}.{name}")
            };
            commands.push(if id == "remove-preview" {
                "remove.preview".into()
            } else {
                id.clone()
            });
            visit(&id, child, commands);
        }
    }

    let mut commands = Vec::new();
    visit("", &Cli::command(), &mut commands);
    for (marker, required) in [
        ("external.review", ["external.preview", "external.register"]),
        (
            "installation.review",
            ["installation.plan", "installation.run"],
        ),
    ] {
        if required
            .iter()
            .all(|id| commands.iter().any(|command| command == id))
        {
            commands.push(marker.into());
        }
    }
    commands
}

// Derive the descriptions from the same commands used by the parser. The groups
// are a task index, not a second command or option definition.
const ROOT_COMMAND_GROUPS: &[(&str, &[&str])] = &[
    (
        "Everyday commands",
        &[
            "setup",
            "install",
            "update",
            "profile",
            "exec",
            "verify",
            "remove",
            "status",
            "port-capabilities",
            "port-capabilities-batch",
        ],
    ),
    (
        "Game files and library",
        &[
            "source",
            "backup",
            "saves",
            "game-settings",
            "library",
            "games",
            "storage",
            "artwork",
            "output",
        ],
    ),
    (
        "Updates and recovery",
        &[
            "check",
            "activate",
            "rollback",
            "cancel",
            "activity",
            "doctor",
            "launch",
            "preparation",
        ],
    ),
    (
        "Advanced and integration",
        &[
            "catalog",
            "auth",
            "plan",
            "installation",
            "external",
            "adopt",
            "launcher-library",
            "ensure",
            "reconcile",
            "channel",
            "policy",
            "paths",
            "remove-preview",
            "tool",
            "dat",
            "capabilities",
            "schema",
            "about",
        ],
    ),
];

fn root_help_template() -> String {
    let commands = Commands::augment_subcommands(clap::Command::new("portcove"));
    let mut template = String::from(
        "{before-help}{name} {version}\n{about-with-newline}\n{usage-heading} {usage}\n\n",
    );
    for (heading, names) in ROOT_COMMAND_GROUPS {
        template.push_str(heading);
        template.push_str(":\n");
        for name in *names {
            if let Some(command) = commands.find_subcommand(name) {
                template.push_str(&format!(
                    "  {:<17} {}\n",
                    name,
                    command
                        .get_about()
                        .map(ToString::to_string)
                        .unwrap_or_default()
                ));
            }
        }
        template.push('\n');
    }
    // A newly introduced command remains visible even before it is assigned to
    // a group. The completeness test also requires its deliberate placement.
    let ungrouped = commands
        .get_subcommands()
        .filter(|command| {
            !command.is_hide_set()
                && !ROOT_COMMAND_GROUPS
                    .iter()
                    .any(|(_, names)| names.contains(&command.get_name()))
        })
        .collect::<Vec<_>>();
    if !ungrouped.is_empty() {
        template.push_str("Other commands:\n");
        for command in ungrouped {
            template.push_str(&format!(
                "  {:<17} {}\n",
                command.get_name(),
                command
                    .get_about()
                    .map(ToString::to_string)
                    .unwrap_or_default()
            ));
        }
        template.push('\n');
    }
    template.push_str("Options:\n{options}\nUse portcove COMMAND --help for arguments and examples.\n\n{after-help}");
    template
}

#[derive(Debug, Parser)]
#[command(
    name = "portcove",
    version,
    about = "Manage native game ports from a local Portcove library.",
    help_template = root_help_template(),
    after_help = "Start with `catalog list`, then `catalog show PORT_ID` and `plan PORT_ID` before installing. Use `status PORT_ID` to inspect readiness and `exec PORT_ID` to launch. External clients can discover `capabilities` and `schema export`, select an explicit `--library`, and use `--json`, `--jsonl`, and `--non-interactive`. Read durable outcomes with `activity` and retained diagnostics with `activity log ACTIVITY_ID`; handle stable exit codes and machine error objects. Human prose is not a parser contract; `exec` keeps game streams raw. See https://github.com/boburning/portcove/blob/main/docs/INTEGRATION-AUTHOR.md."
)]
pub(crate) struct Cli {
    /// Include redacted technical errors, activity details, and inspection file hashes in human output.
    #[arg(long, global = true)]
    pub(crate) technical_details: bool,
    /// Select a library for this invocation; overrides the saved default and PORTCOVE_LIBRARY.
    #[arg(long, global = true, env = "PORTCOVE_LIBRARY")]
    pub(crate) library: Option<PathBuf>,
    #[cfg(feature = "qualification-fixtures")]
    #[arg(
        long,
        global = true,
        hide = true,
        requires = "qualification_provider_library"
    )]
    pub(crate) qualification_provider_origin: Option<String>,
    #[cfg(feature = "qualification-fixtures")]
    #[arg(long, global = true, hide = true, requires_all = ["qualification_provider_origin", "library"])]
    pub(crate) qualification_provider_library: Option<PathBuf>,
    /// Write one versioned JSON response to standard output for an external client.
    #[arg(long, global = true, conflicts_with = "jsonl")]
    pub(crate) json: bool,
    /// Stream versioned JSON Lines progress events and a final result to standard output.
    #[arg(long, global = true, conflicts_with = "json")]
    pub(crate) jsonl: bool,
    /// Do not prompt; commands needing confirmation require --yes and any reviewed fingerprint.
    #[arg(long, global = true)]
    pub(crate) non_interactive: bool,
    /// Increase diagnostic logging on stderr; use -vv for more detail.
    #[arg(short, long, action = clap::ArgAction::Count, global = true)]
    pub(crate) verbose: u8,
    #[command(subcommand)]
    pub(crate) command: Commands,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Commands {
    /// Import and select local artwork independently of game installation.
    Artwork {
        #[command(subcommand)]
        command: ArtworkCommand,
    },
    /// Select, inspect, export, import, or move a Portcove library.
    Library {
        #[command(subcommand)]
        command: LibraryCommand,
    },
    /// Inspect or configure GitHub authentication for release downloads.
    Auth {
        #[command(subcommand)]
        command: AuthCommand,
    },
    /// Create, inspect, restore, or delete managed saved-data backups.
    Backup {
        #[command(subcommand)]
        command: BackupCommand,
    },
    /// Review, export, or import portable saves for a qualified game version.
    Saves {
        #[command(subcommand)]
        command: SavesCommand,
    },
    /// Read, review, or apply one retained installation's declared game setting.
    GameSettings {
        #[command(subcommand)]
        command: GameSettingsCommand,
    },
    /// Browse ports and inspect or update the trusted catalog.
    Catalog {
        #[command(subcommand)]
        command: CatalogCommand,
    },
    /// Discover and register player-owned game files without uploading them.
    Source {
        #[command(subcommand)]
        command: SourceCommand,
    },
    /// Inspect or register a player-owned, catalog-accepted runtime without copying it.
    External {
        #[command(subcommand)]
        command: ExternalCommand,
    },
    /// Manage stable local profiles and their immutable revisions.
    Profile {
        #[command(subcommand)]
        command: crate::profile::ProfileCommand,
    },
    /// Download an upstream package and continue setup in a user-owned folder.
    Setup {
        #[command(subcommand)]
        command: crate::setup::SetupCommand,
    },
    /// Inspect and configure optional disc preparation tools for this host.
    Tool {
        #[command(subcommand)]
        command: ToolCommand,
    },
    /// Manage No-Intro or Redump DAT files used only to name selected game files.
    Dat {
        #[command(subcommand)]
        command: DatCommand,
    },
    /// Show setup routes, feature availability, and scoped known issues.
    PortCapabilities {
        /// Stable catalog or retained listing identity.
        port_id: String,
    },
    /// Read several capability reports in one process; each port succeeds or fails alone.
    PortCapabilitiesBatch {
        /// Stable catalog or retained listing identity; repeat for several, in output order.
        #[arg(long = "port", required = true)]
        ports: Vec<String>,
    },
    /// Show installation, game-file, launch, and update readiness.
    Status {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: Option<String>,
    },
    /// Read recent operations and their durable outcomes.
    Activity {
        #[command(subcommand)]
        command: Option<ActivityCommand>,
        /// Maximum recent activities to return (1 to 200).
        #[arg(long, default_value_t = 50, value_parser = clap::value_parser!(u16).range(1..=200))]
        limit: u16,
    },
    /// Request cancellation of a running operation by its activity ID.
    Cancel {
        /// Operation ID from `portcove activity`; inspect its current state before recovery or cancellation.
        operation_id: String,
    },
    /// Save games to the Library without installing, registering files or launching.
    Games {
        #[command(subcommand)]
        command: GamesCommand,
    },
    /// Read a caller-known durable launch request without starting or recovering a game.
    Launch {
        #[command(subcommand)]
        command: LaunchCommand,
    },
    /// Show library storage use and managed locations.
    Storage,
    /// Diagnose host, library, and tool prerequisites.
    Doctor,
    /// Show Portcove product and version information without opening a library.
    About,
    /// Preview requirements and actions for installing a port.
    Plan {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Game release channel: stable, preview or rolling; beta remains a compatibility alias for preview.
        #[arg(long, value_enum)]
        channel: Option<ChannelArg>,
        /// Destination for a new managed installation; an existing installation is not moved.
        #[arg(long)]
        output_dir: Option<PathBuf>,
    },
    /// Review managed installs and retain exact local builds for stable setups.
    Installation {
        #[command(subcommand)]
        command: InstallationCommand,
    },
    /// Inspect and prepare exact managed game inputs.
    Preparation {
        #[command(subcommand)]
        command: PreparationCommand,
    },
    /// Show managed installation and persistent-data paths for a port.
    Paths {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
    },
    /// Check installed ports for available game updates without applying them.
    Check(UpdateTargetArgs),
    /// Check installed ports and follow each port's game update settings.
    Reconcile(UpdateTargetArgs),
    /// Install or stage a selected port release in its managed destination.
    Install(InstallArgs),
    /// Review and register an existing managed port installation.
    Adopt(AdoptArgs),
    /// Inventory another launcher's library before copying its games with `adopt`.
    LauncherLibrary {
        #[command(subcommand)]
        command: LauncherLibraryCommand,
    },
    /// Reuse the current installation when its required runtime is present, or install a selected release.
    Ensure(EnsureArgs),
    /// Install or stage available game updates for installed ports.
    Update(UpdateArgs),
    /// Check installed files against the full recorded installation manifest.
    Verify {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
    },
    /// Apply a saved release as the current installed version.
    Activate {
        /// Port with a saved release retained for later.
        port_id: String,
    },
    /// Return to the retained previous installed version after checking its files.
    Rollback {
        /// Port whose retained previous version should become current.
        port_id: String,
    },
    /// Read the exact managed-version removal preview without changing files.
    RemovePreview {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
    },
    /// Remove managed installed versions while keeping persistent saved data.
    Remove {
        /// Port whose managed installed versions should be removed.
        port_id: String,
        /// Confirm the reviewed removal without an interactive prompt.
        #[arg(long)]
        yes: bool,
        /// Require the current removal inventory to match a separately reviewed preview.
        #[arg(long)]
        expected_preview: Option<String>,
    },
    /// Set the preferred game-release channel for a port.
    Channel {
        #[command(subcommand)]
        command: ChannelCommand,
    },
    /// Set how Portcove handles future game updates for a port.
    Policy {
        #[command(subcommand)]
        command: PolicyCommand,
    },
    /// Review or change where future game installs are placed.
    Output {
        #[command(subcommand)]
        command: OutputCommand,
    },
    /// Launch an installed port with inherited game streams and its exit code.
    #[command(
        after_help = "Pass game arguments after --. Native executables receive these arguments unchanged; Windows batch launchers reject caller-supplied arguments. The game inherits standard input, standard output and standard error. Its exit code becomes the command result, so exec cannot use --json or --jsonl. Use machine modes for management commands, then plain exec for launch."
    )]
    Exec(ExecArgs),
    /// Discover supported CLI operations and machine contract versions.
    Capabilities,
    /// Export authoritative machine input or output JSON schemas.
    Schema {
        #[command(subcommand)]
        command: SchemaCommand,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum ActivityCommand {
    /// Read the retained, redacted diagnostic capture for one activity.
    Log {
        /// Activity ID from `portcove activity`; reads only its retained diagnostic capture.
        activity_id: String,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum InstallationCommand {
    /// Resolve the exact release, destination and registered inputs without mutation.
    Plan {
        /// Catalog port ID whose managed install should be reviewed.
        port_id: String,
        /// Reviewed native package choice ID for this first installation.
        #[arg(long)]
        package: Option<String>,
    },
    /// Install only when the reviewed inputs still match under the port lock.
    Run {
        /// Catalog port ID used for the preceding installation plan.
        port_id: String,
        /// Exact reviewed package choice ID used when planning this install.
        #[arg(long)]
        package: Option<String>,
        /// Plan SHA-256 returned by `installation plan`; changed inputs refuse the install.
        #[arg(long)]
        expected_plan: String,
        /// Accept the exact shared-preferences scope shown by this plan. --yes alone is insufficient.
        #[arg(long)]
        acknowledge_shared_preferences: bool,
        /// Confirm this reviewed install without a prompt; the plan check still applies.
        #[arg(long)]
        yes: bool,
    },
    /// Check which Microsoft runtimes the installed game's program needs and whether Windows has them.
    Runtimes {
        /// Catalog port ID of the installed or registered game.
        port_id: String,
    },
    /// Show each installation's recorded package shape and shadow release-drift verdict.
    PackageShape {
        /// Catalog port ID whose installations should be shown.
        port_id: String,
    },
    /// Inspect retained local builds and the setup references protecting them from cleanup.
    Retained {
        /// Stable catalog port ID; retained builds are local, not a historical release list.
        port_id: String,
    },
    /// Resolve one setup's exact retained build and its current availability without mutation.
    Reference {
        /// Catalog port ID owning the setup reference; run `portcove catalog list` to find it.
        port_id: String,
        /// Stable setup identity, independent of its display name and source profile.
        setup_id: String,
    },
    /// Review binding a stable setup to one already accepted local install without mutation.
    ReferencePlan {
        /// Catalog port ID owning the retained install; run `portcove catalog list` to find it.
        port_id: String,
        /// Stable setup identity, independent of its display name and source profile.
        setup_id: String,
        /// Exact install ID from `installation retained`; a version label is insufficient.
        install_id: String,
    },
    /// Bind only the exact reviewed local build; existing active selection does not change.
    ReferenceBind {
        /// Catalog port ID used in the preceding `installation reference-plan` review.
        port_id: String,
        /// Stable setup identity from the binding review.
        setup_id: String,
        /// Exact install ID from the binding review.
        install_id: String,
        /// Review SHA-256 from `installation reference-plan`; changed inputs refuse the binding.
        #[arg(long)]
        expected_preview: String,
        /// Confirm the reviewed binding without a prompt; the review check still applies.
        #[arg(long)]
        yes: bool,
    },
    /// Review removing a setup reference without deleting the retained build or player data.
    ReferenceRemovalPlan {
        /// Catalog port ID owning the reference to remove; run `portcove catalog list` to find it.
        port_id: String,
        /// Stable setup identity whose reference should be removed.
        setup_id: String,
    },
    /// Remove only the reviewed setup reference; later cleanup still respects other protections.
    ReferenceRemove {
        /// Catalog port ID used in the preceding `installation reference-removal-plan` review.
        port_id: String,
        /// Stable setup identity from the removal review.
        setup_id: String,
        /// Review SHA-256 from `installation reference-removal-plan`; changed inputs refuse removal.
        #[arg(long)]
        expected_preview: String,
        /// Confirm the reviewed reference removal without prompting; no build files are deleted.
        #[arg(long)]
        yes: bool,
    },
    /// Review ending the offer to recover one superseded build; its files and player data stay in place.
    ReferenceRetirePlan {
        /// Catalog port ID owning the setup reference; run `portcove catalog list` to find it.
        port_id: String,
        /// Stable setup identity whose offered recovery revision should be retired.
        setup_id: String,
        /// Revision number from `history[].revision` in `installation reference`.
        revision: u64,
    },
    /// Retire only the reviewed recovery revision; later cleanup still respects other protections.
    ReferenceRetire {
        /// Catalog port ID used in the preceding `installation reference-retire-plan` review.
        port_id: String,
        /// Stable setup identity from the retirement review.
        setup_id: String,
        /// Revision number from the retirement review.
        revision: u64,
        /// Review SHA-256 from `installation reference-retire-plan`; changed inputs refuse retirement.
        #[arg(long)]
        expected_preview: String,
        /// Confirm the reviewed retirement without prompting; no build files are deleted.
        #[arg(long)]
        yes: bool,
    },
    /// List this game's installed versions, their size on disk and why each one is kept.
    Generations {
        /// Catalog port ID whose managed installation versions should be listed.
        port_id: String,
    },
    /// Review removing superseded installed versions that nothing uses; changes nothing.
    ReclaimPlan {
        /// Catalog port ID whose superseded installed versions should be reviewed.
        port_id: String,
    },
    /// Remove exactly the reviewed superseded versions; player data and saves stay in place.
    Reclaim {
        /// Catalog port ID used in the preceding `installation reclaim-plan` review.
        port_id: String,
        /// Plan SHA-256 from `installation reclaim-plan`; changed inputs refuse the cleanup.
        #[arg(long)]
        expected_plan: String,
        /// Confirm the reviewed cleanup without a prompt; the plan check still applies.
        #[arg(long)]
        yes: bool,
    },
    /// Cancel an interrupted cleanup: move its folders back where possible; deletes nothing.
    ReclaimAbandon {
        /// Catalog port ID whose interrupted cleanup should be cancelled.
        port_id: String,
        /// Pending plan SHA-256 from `installation generations`; omit only when its record is unreadable.
        #[arg(long)]
        expected_plan: Option<String>,
        /// Drop the cleanup record even if some versions cannot be moved back; deletes nothing and lists where their files are. Needs `--expected-plan`.
        #[arg(long)]
        release_unrestored: bool,
        /// Confirm the cancellation without a prompt.
        #[arg(long)]
        yes: bool,
    },
    #[cfg(feature = "qualification-fixtures")]
    #[command(hide = true)]
    QualificationUpdatePlan {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
    },
    #[cfg(feature = "qualification-fixtures")]
    #[command(hide = true)]
    QualificationUpdateRun {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Exact plan SHA-256 returned by the preceding review; changed inputs refuse the action.
        #[arg(long)]
        expected_plan: String,
        /// Accept the exact shared-preferences scope shown in the reviewed preview; --yes alone is insufficient.
        #[arg(long)]
        acknowledge_shared_preferences: bool,
        /// Confirm the reviewed action without prompting.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum ArtworkSlotArg {
    Cover,
    Detail,
    Landscape,
    Logo,
}

impl From<ArtworkSlotArg> for portcove_core::ArtworkSlot {
    fn from(slot: ArtworkSlotArg) -> Self {
        match slot {
            ArtworkSlotArg::Cover => Self::Cover,
            ArtworkSlotArg::Detail => Self::Detail,
            ArtworkSlotArg::Landscape => Self::Landscape,
            ArtworkSlotArg::Logo => Self::Logo,
        }
    }
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum SteamGridDbArtworkRoleArg {
    PortraitCover,
    LandscapeCover,
    HeroBanner,
    Logo,
}

impl From<SteamGridDbArtworkRoleArg> for portcove_core::SteamGridDbArtworkRole {
    fn from(role: SteamGridDbArtworkRoleArg) -> Self {
        match role {
            SteamGridDbArtworkRoleArg::PortraitCover => Self::PortraitCover,
            SteamGridDbArtworkRoleArg::LandscapeCover => Self::LandscapeCover,
            SteamGridDbArtworkRoleArg::HeroBanner => Self::HeroBanner,
            SteamGridDbArtworkRoleArg::Logo => Self::Logo,
        }
    }
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum DestinationArtworkRoleArg {
    PortraitCover,
    LandscapeCover,
    HeroBanner,
}

impl From<DestinationArtworkRoleArg> for portcove_core::DestinationArtworkRole {
    fn from(role: DestinationArtworkRoleArg) -> Self {
        match role {
            DestinationArtworkRoleArg::PortraitCover => Self::PortraitCover,
            DestinationArtworkRoleArg::LandscapeCover => Self::LandscapeCover,
            DestinationArtworkRoleArg::HeroBanner => Self::HeroBanner,
        }
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum SteamGridDbCommand {
    /// Show whether a SteamGridDB API key is saved; the key itself is never shown.
    Status,
    /// Save your SteamGridDB API key in this host's secure credential store.
    #[command(
        after_help = "With --non-interactive, artwork steamgriddb set-key requires --stdin. Never place a key in command-line arguments."
    )]
    SetKey {
        #[arg(
            long,
            help = "Read the key from standard input without placing it in argv"
        )]
        stdin: bool,
    },
    /// Remove the saved SteamGridDB API key from this host.
    ClearKey,
    /// Search SteamGridDB games by name; matches are proposals, not identities.
    Search {
        /// Game name to search for, up to 120 characters.
        term: String,
    },
    /// Choose one SteamGridDB image for a port's cover, detail or landscape image.
    #[command(
        after_help = "Cover uses portrait images, detail uses hero images and landscape uses wide grid images. Portcove looks the image up again with your key, downloads it without sending your key, and keeps the artist credit with the copy in your library. The previous choice is replaced only if the image is valid and the choice revision has not changed."
    )]
    Choose {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Artwork slot to change; cover is the library image, detail is the detail view image, and landscape is the wide cover Steam uses as its library capsule.
        #[arg(long, value_enum, default_value = "cover")]
        slot: ArtworkSlotArg,
        /// SteamGridDB game ID from `artwork steamgriddb search`.
        #[arg(long)]
        game: u64,
        /// SteamGridDB image ID from `artwork steamgriddb candidates`.
        #[arg(long)]
        candidate: u64,
        /// Require the artwork revision to match the value previously read.
        #[arg(long)]
        expected_revision: Option<u64>,
    },
    /// Check whether SteamGridDB still lists each SteamGridDB image in your library.
    #[command(
        after_help = "Uses your own API key. Portcove records what it finds beside each image's credit. An image counts as no longer listed only when SteamGridDB returns a complete listing for its game, role, size and format that leaves it out; anything less is reported as not confirmed. When SteamGridDB's image server also says the file is gone, or a check at least a day later still finds it missing, Portcove removes its copy of an image you didn't import yourself; your choice and the credit are kept, choosing the image again restores it, and nothing changes in Steam. Each run starts with the images checked longest ago and stops after three minutes."
    )]
    CheckListings,
    /// List proposed static images for a SteamGridDB game and artwork role.
    Candidates {
        /// SteamGridDB game ID from `artwork steamgriddb search`.
        game_id: u64,
        /// Artwork role to propose images for.
        #[arg(long, value_enum)]
        role: SteamGridDbArtworkRoleArg,
        /// Provider page of 50 images, starting at 0. An empty page ends the listing.
        #[arg(long, default_value_t = 0)]
        page: u32,
    },
}

impl SteamGridDbCommand {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Status => "artwork.steamgriddb.status",
            Self::SetKey { .. } => "artwork.steamgriddb.set-key",
            Self::ClearKey => "artwork.steamgriddb.clear-key",
            Self::Search { .. } => "artwork.steamgriddb.search",
            Self::Candidates { .. } => "artwork.steamgriddb.candidates",
            Self::Choose { .. } => "artwork.steamgriddb.choose",
            Self::CheckListings => "artwork.steamgriddb.check-listings",
        }
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum ArtworkCommand {
    /// Observe a semantic destination role without fetching or writing artwork.
    Handoff {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Destination image role to observe; the result identifies any exact local original available.
        #[arg(long, value_enum)]
        role: DestinationArtworkRoleArg,
    },
    /// Read exact accepted local original bytes against a previously observed binding.
    HandoffBytes {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Destination image role to observe; the result identifies any exact local original available.
        #[arg(long, value_enum)]
        role: DestinationArtworkRoleArg,
        /// Require the library identity returned by artwork handoff; another library refuses the read.
        #[arg(long)]
        expected_library_id: String,
        /// Require the artwork revision returned by the preceding observation; changed artwork refuses the operation.
        #[arg(long)]
        expected_revision: u64,
        /// Require the complete original asset SHA-256 returned by artwork handoff.
        #[arg(long)]
        expected_asset_sha256: String,
    },
    /// Show the effective artwork and source for a port and slot.
    Show {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Artwork slot to inspect or change; cover is the library image, detail is the detail view image, and landscape is the wide cover Steam uses as its library capsule.
        #[arg(long, value_enum, default_value = "cover")]
        slot: ArtworkSlotArg,
    },
    /// Import a local image for one port without changing its installation.
    Import {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Local image file to import; the original stays outside Portcove ownership.
        path: PathBuf,
        /// Artwork slot to inspect or change; cover is the library image, detail is the detail view image, and landscape is the wide cover Steam uses as its library capsule.
        #[arg(long, value_enum, default_value = "cover")]
        slot: ArtworkSlotArg,
        /// Require the artwork revision to match the value previously read.
        #[arg(long)]
        expected_revision: Option<u64>,
    },
    /// Return a port and slot to catalog or generated artwork.
    Reset {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Artwork slot to inspect or change; cover is the library image, detail is the detail view image, and landscape is the wide cover Steam uses as its library capsule.
        #[arg(long, value_enum, default_value = "cover")]
        slot: ArtworkSlotArg,
        /// Require the artwork revision to match the value previously read.
        #[arg(long)]
        expected_revision: Option<u64>,
    },
    /// Hide selected and automatic artwork for one port and slot.
    Suppress {
        /// Catalog port ID.
        port_id: String,
        /// Artwork slot to hide.
        #[arg(long, value_enum, default_value = "cover")]
        slot: ArtworkSlotArg,
        /// Require the artwork revision returned by the preceding artwork show.
        #[arg(long)]
        expected_revision: u64,
    },
    /// Show hidden artwork again with the selection it kept while hidden.
    Unhide {
        /// Catalog port ID.
        port_id: String,
        /// Artwork slot to show again.
        #[arg(long, value_enum, default_value = "cover")]
        slot: ArtworkSlotArg,
        /// Require the artwork revision returned by the preceding artwork show.
        #[arg(long)]
        expected_revision: u64,
    },
    /// Remove only regenerable artwork cache files.
    ClearCache,
    /// List imported artwork assets no longer referenced by a port.
    Unused,
    /// Look up proposed artwork on SteamGridDB with your own API key.
    #[command(
        after_help = "SteamGridDB lookups use only your own API key from steamgriddb.com/profile/preferences/api. Portcove never ships a key. Results are proposals with author attribution; they choose no artwork and write nothing to Steam."
    )]
    Steamgriddb {
        #[command(subcommand)]
        command: SteamGridDbCommand,
    },
    /// Delete one unreferenced imported asset after confirmation.
    RemoveUnused {
        /// Full SHA-256 of an unused imported asset from `artwork unused`; referenced assets cannot be removed.
        asset_sha256: String,
        /// Confirm the reviewed action without prompting.
        #[arg(long)]
        yes: bool,
    },
}

impl ArtworkCommand {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Handoff { .. } => "artwork.handoff",
            Self::HandoffBytes { .. } => "artwork.handoff-bytes",
            Self::Show { .. } => "artwork.show",
            Self::Import { .. } => "artwork.import",
            Self::Reset { .. } => "artwork.reset",
            Self::Suppress { .. } => "artwork.suppress",
            Self::Unhide { .. } => "artwork.unhide",
            Self::Steamgriddb { command } => command.name(),
            Self::ClearCache => "artwork.clear-cache",
            Self::Unused => "artwork.unused",
            Self::RemoveUnused { .. } => "artwork.remove-unused",
        }
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum GamesCommand {
    /// List explicitly saved Library entries, independent of installation state.
    List,
    /// Save catalog games to the Library; nothing is downloaded, installed or registered.
    Add {
        /// Catalog port IDs to save; repeating an ID is idempotent. At most 512 per command.
        #[arg(required = true, num_args = 1..)]
        port_ids: Vec<String>,
    },
    /// Forget one saved entry without changing installations, registrations or game files.
    Remove {
        /// Catalog port ID of the saved entry.
        port_id: String,
    },
    /// Review first installs for several games at once; nothing changes.
    BatchPlan {
        /// Catalog port IDs to review together. At most 512 per batch.
        #[arg(required = true, num_args = 1..)]
        port_ids: Vec<String>,
    },
    /// Save the reviewed games to the Library and install each one whose plan is unchanged.
    BatchRun {
        /// Reviewed game and plan digest from `games batch-plan`, as PORT_ID=PLAN_SHA256. Repeat per game.
        #[arg(long = "item", value_name = "PORT_ID=PLAN_SHA256", required = true)]
        items: Vec<String>,
        /// Confirm this reviewed batch without a prompt; each plan is still checked before it runs.
        #[arg(long)]
        yes: bool,
    },
    /// Continue an interrupted batch. Finished games are never repeated.
    BatchResume {
        /// Batch ID returned by `games batch-run`.
        batch_id: String,
        /// Confirm continuing without a prompt; each plan is still checked before it runs.
        #[arg(long)]
        yes: bool,
    },
    /// Stop games in a batch that have not started. A running install finishes or cleans up normally.
    BatchCancel {
        /// Batch ID returned by `games batch-run`.
        batch_id: String,
    },
    /// Show each game's state in a batch without changing anything.
    BatchShow {
        /// Batch ID returned by `games batch-run`.
        batch_id: String,
    },
    /// Choose what Portcove does about one game over time. Discover-only is the default.
    Intent {
        /// Catalog port ID.
        port_id: String,
        /// discover-only, notify, set-up-when-ready or ignored.
        #[arg(value_enum)]
        mode: GameIntentMode,
    },
    /// Reassess remembered choices against current files, catalog and tools; changes nothing.
    Intents,
    /// Show or change whether ready notices are shown. Never changes a game's choice or
    /// automatic setup.
    Notices {
        /// on or off. Omit to show the current setting without changing it.
        #[arg(value_enum)]
        state: Option<NoticeState>,
    },
    /// Mark ready games as seen so the same opportunity is not reported again.
    IntentsAcknowledge {
        /// Ready game and plan digest from `games intents`, as PORT_ID=PLAN_SHA256. Repeat per game.
        #[arg(long = "item", value_name = "PORT_ID=PLAN_SHA256", required = true)]
        items: Vec<String>,
    },
    /// Install every set-up-when-ready game that is ready now, and eligible games in
    /// folders with automatic setup turned on. Never launches a game.
    SetupReady,
    /// Turn automatic setup for one saved game-file folder on or off. Off by default.
    FolderSetup {
        /// Folder ID from `source roots`.
        root_id: String,
        /// existing-and-future, future-only (needs a complete current scan) or off.
        #[arg(value_enum)]
        mode: FolderSetupMode,
    },
    /// Choose which game to set up from a folder for files several games can use.
    FolderSetupChoose {
        /// Folder ID from `source roots`.
        root_id: String,
        /// Source profile of the files, as shown by `games setup-ready`.
        #[arg(long = "files", value_name = "PROFILE_ID")]
        profile_id: String,
        /// Catalog port ID to set up for those files.
        #[arg(long = "game", value_name = "PORT_ID")]
        port_id: String,
    },
    /// Choose whether automatic setup from a folder copies each game's required
    /// files into Portcove's game-file folder (originals are never moved).
    FolderSetupCopy {
        /// Folder ID from `source roots`.
        root_id: String,
        /// on: register a local copy; off: use files where they are.
        #[arg(value_enum)]
        copy: FolderSetupCopy,
    },
    /// List folders with automatic setup turned on; changes nothing.
    FolderSetups,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum FolderSetupCopy {
    On,
    Off,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum FolderSetupMode {
    ExistingAndFuture,
    FutureOnly,
    Off,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum NoticeState {
    On,
    Off,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum GameIntentMode {
    DiscoverOnly,
    Notify,
    SetUpWhenReady,
    Ignored,
}

impl From<GameIntentMode> for portcove_core::PortIntentMode {
    fn from(mode: GameIntentMode) -> Self {
        match mode {
            GameIntentMode::DiscoverOnly => Self::DiscoverOnly,
            GameIntentMode::Notify => Self::Notify,
            GameIntentMode::SetUpWhenReady => Self::SetUpWhenReady,
            GameIntentMode::Ignored => Self::Ignored,
        }
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum LaunchCommand {
    /// Return the retained request, or null when absent; absence is not a successful outcome.
    Show {
        /// Durable launch request UUID supplied to exec or returned by its authoritative readback.
        request_id: Uuid,
    },
    /// Recover an unfinished request after its recorded supervisor has exited.
    Recover {
        /// Durable launch request UUID supplied to exec or returned by its authoritative readback.
        request_id: Uuid,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum ExternalCommand {
    /// Review a separate managed copy while retaining the current external installation.
    ManagedPreview {
        /// Catalog port ID whose current external registration must stay usable during review.
        port_id: String,
        /// Managed release channel to review; defaults to the installation's saved channel.
        #[arg(long)]
        channel: Option<ChannelArg>,
        /// Separate managed output folder; the external folder cannot be reused.
        #[arg(long)]
        output_directory: Option<PathBuf>,
    },
    /// Prepare a verified managed copy, then switch registration without touching external files.
    ChangeToManaged {
        /// Catalog port ID from the preceding external managed-preview review.
        port_id: String,
        /// Managed release channel matching the preceding preview and its reviewed policy.
        #[arg(long)]
        channel: Option<ChannelArg>,
        /// Separate managed output folder matching the preview; external files stay in place.
        #[arg(long)]
        output_directory: Option<PathBuf>,
        /// SHA-256 from `external managed-preview`; changed facts refuse the route change.
        #[arg(long)]
        expected_preview: String,
        /// Confirm the separate managed copy; external files stay in place and are not adopted.
        #[arg(long)]
        yes: bool,
    },
    /// Review new executable, directory and arguments for an existing selected installation.
    SelectRelinkPreview {
        /// Catalog port ID with an existing user-selected executable registration.
        port_id: String,
        /// Existing replacement native executable or supported native launcher to review.
        executable: PathBuf,
        /// Existing working directory to use when launching the replacement executable.
        #[arg(long)]
        working_directory: PathBuf,
        /// One literal argument per occurrence, in launch order; no shell command is interpreted.
        #[arg(long = "arg", allow_hyphen_values = true)]
        arguments: Vec<String>,
    },
    /// Save reviewed launch details; preserve the old and new external files.
    SelectRelink {
        /// Catalog port ID from the preceding external select-relink-preview review.
        port_id: String,
        /// Exact replacement native executable or launcher path shown in the preceding review.
        executable: PathBuf,
        /// Exact working directory shown in the preceding relink review.
        #[arg(long)]
        working_directory: PathBuf,
        /// One literal argument per occurrence, matching the reviewed launch details and order.
        #[arg(long = "arg", allow_hyphen_values = true)]
        arguments: Vec<String>,
        /// Exact select-relink-preview SHA-256; changed executable, directory or arguments require a fresh review.
        #[arg(long)]
        expected_preview: String,
        /// Confirm the reviewed change to registered launch details without prompting.
        #[arg(long)]
        yes: bool,
    },
    /// Review an executable you manage yourself, without claiming package authenticity.
    SelectPreview {
        /// Catalog port ID offering user-selected executable registration.
        port_id: String,
        /// Existing native game executable or supported native launcher to review.
        executable: PathBuf,
        /// Existing working directory used when launching the selected executable.
        #[arg(long)]
        working_directory: PathBuf,
        /// One literal argument per occurrence; no shell command is interpreted.
        #[arg(long = "arg", allow_hyphen_values = true)]
        arguments: Vec<String>,
    },
    /// Register the explicitly reviewed executable; all external files stay user-owned.
    Select {
        /// Catalog port ID from the preceding external select-preview review.
        port_id: String,
        /// Exact native executable or launcher path shown in the preceding review.
        executable: PathBuf,
        /// Exact working directory shown in the preceding executable review.
        #[arg(long)]
        working_directory: PathBuf,
        /// One literal argument per occurrence, matching the reviewed launch details.
        #[arg(long = "arg", allow_hyphen_values = true)]
        arguments: Vec<String>,
        /// Exact select-preview SHA-256; changed executable, directory or arguments refuse registration.
        #[arg(long)]
        expected_preview: String,
        /// Confirm saving the reviewed launch details without prompting; launching is a separate command.
        #[arg(long)]
        yes: bool,
    },
    /// Review a local executable for a public GitHub port that Portcove does not list yet.
    SelectProjectPreview {
        /// The public GitHub project's main HTTPS address.
        project_url: String,
        /// The native game executable or launcher you chose.
        executable: PathBuf,
        /// Existing working directory for the selected executable.
        #[arg(long)]
        working_directory: PathBuf,
        /// One literal launch argument per occurrence.
        #[arg(long = "arg", allow_hyphen_values = true)]
        arguments: Vec<String>,
    },
    /// Save the reviewed launch details for a personal upstream project.
    SelectProject {
        /// Exact public GitHub project address used in the review.
        project_url: String,
        /// Exact native executable or launcher path shown in the review.
        executable: PathBuf,
        /// Exact working directory shown in the review.
        #[arg(long)]
        working_directory: PathBuf,
        /// One literal launch argument per occurrence, in the reviewed order.
        #[arg(long = "arg", allow_hyphen_values = true)]
        arguments: Vec<String>,
        /// Exact fingerprint from external select-project-preview.
        #[arg(long)]
        expected_preview: String,
        /// Confirm saving the reviewed registration without a prompt.
        #[arg(long)]
        yes: bool,
    },
    /// Review a replacement folder against the existing retained runtime contract.
    RelinkPreview {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Replacement runtime folder to check against the retained registration contract.
        path: PathBuf,
    },
    /// Change only the registered external folder; preserve all external files.
    Relink {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Replacement folder from external relink-preview; external files are used in place.
        path: PathBuf,
        /// Exact preview fingerprint returned by the preceding review; changed inputs refuse the action.
        #[arg(long)]
        expected_preview: String,
        /// Accept the exact shared-preferences scope shown in the reviewed preview; --yes alone is insufficient.
        #[arg(long)]
        acknowledge_shared_preferences: bool,
        /// Confirm the reviewed action without prompting.
        #[arg(long)]
        yes: bool,
    },
    /// Compare a player-owned runtime with the exact accepted package contract.
    Preview {
        /// Catalog port ID offering use-in-place runtime registration.
        port_id: String,
        /// Root folder of the already prepared runtime; no files are copied.
        path: PathBuf,
    },
    /// Register a reviewed runtime; no external file becomes Portcove-owned.
    Register {
        /// Catalog port ID offering use-in-place runtime registration.
        port_id: String,
        /// Root folder of the already prepared runtime; Portcove uses it in place.
        path: PathBuf,
        /// Require the exact external preview reviewed by the caller.
        #[arg(long)]
        expected_preview: Option<String>,
        /// Accept the displayed shared preference rewrite scope for this exact preview.
        #[arg(long, requires = "expected_preview")]
        acknowledge_shared_preferences: bool,
        /// Confirm the freshly reviewed registration without a prompt; files are rechecked.
        #[arg(long)]
        yes: bool,
    },
    /// Review registration removal without changing any external files.
    RemovalPreview {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
    },
    /// Remove only Portcove's registration, preserving every external file.
    Remove {
        /// Catalog port ID whose external registration should be forgotten.
        port_id: String,
        /// Require the exact removal preview reviewed by the caller.
        #[arg(long)]
        expected_preview: Option<String>,
        /// Confirm forgetting the registration without a prompt; external files stay in place.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum AuthCommand {
    /// Show whether release-download credentials are available.
    Status,
    /// Sign in to GitHub with a browser code and save the resulting credential.
    #[command(
        after_help = "Open the displayed GitHub URL and enter its code. Keep this command running until sign-in finishes; Ctrl-C cancels the waiting sign-in. For unattended downloads, set PORTCOVE_GITHUB_TOKEN instead."
    )]
    Login,
    /// Save a supplied GitHub token for release downloads.
    #[command(
        after_help = "With --non-interactive, auth set-token requires --stdin. You can also set PORTCOVE_GITHUB_TOKEN for this process without saving a credential. Never place a token in command-line arguments."
    )]
    SetToken {
        #[arg(
            long,
            help = "Read the token from standard input without placing it in argv"
        )]
        stdin: bool,
    },
    /// Remove the saved GitHub credential from this host.
    Logout,
}

#[derive(Debug, Subcommand)]
pub(crate) enum BackupCommand {
    /// Review the exact qualified Ghostship 2.0.0 snapshot recovery route.
    GhostshipLegacyPlan {
        /// Backup ID from `backup list PORT_ID`; select the snapshot for the intended port.
        backup_id: String,
    },
    /// Recover qualified legacy data into a fresh retained-runtime derivative.
    GhostshipLegacyRecover {
        /// Backup ID from `backup list PORT_ID`; select the snapshot for the intended port.
        backup_id: String,
        /// Exact plan SHA-256 returned by the preceding review; changed inputs refuse the action.
        #[arg(long)]
        expected_plan: String,
        /// Confirm the reviewed action without prompting.
        #[arg(long)]
        yes: bool,
    },
    /// Copy and verify managed persistent data for one port.
    Create {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
    },
    /// List retained backups and their verification state.
    List {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
    },
    /// Delete one backup after confirmation; does not remove live saved data.
    Delete {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Backup ID from `backup list PORT_ID`; select the snapshot for the intended port.
        backup_id: String,
        /// Confirm permanent removal of this backup.
        #[arg(long)]
        yes: bool,
    },
    /// Restore a selected backup after confirmation.
    Restore {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Backup ID from `backup list PORT_ID`; select the snapshot for the intended port.
        backup_id: String,
        /// Confirm replacement of the affected managed saved data.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, clap::Args)]
pub(crate) struct SaveImportChoiceArgs {
    /// Remove save slots that exist only on this device and not in the file.
    #[arg(long)]
    pub(crate) remove_local_only_saves: bool,
    /// Replace this device's progress when both devices have new progress.
    /// It stays in a safety backup either way.
    #[arg(long)]
    pub(crate) replace_diverged_progress: bool,
}

#[derive(Debug, Subcommand)]
pub(crate) enum SavesCommand {
    /// Show which files an export would contain and which stay on this device.
    ExportPreview {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
    },
    /// Write the reviewed saves to a new file. Never replaces an existing file.
    Export {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// New file to create.
        #[arg(long)]
        output: PathBuf,
        /// `content_sha256` from `saves export-preview`; changed saves refuse.
        #[arg(long)]
        expected_content: String,
    },
    /// Review what importing a portable save file would change.
    ImportPreview {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Portable save file made by `saves export`.
        file: PathBuf,
        #[command(flatten)]
        choices: SaveImportChoiceArgs,
    },
    /// Show this game's saves in a folder you chose for moving saves between devices.
    FolderStatus {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Existing folder you chose (removable drive, share or synced folder).
        #[arg(long)]
        folder: PathBuf,
    },
    /// Copy this device's reviewed saves into the folder. Never replaces files there.
    FolderPush {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Existing folder you chose (removable drive, share or synced folder).
        #[arg(long)]
        folder: PathBuf,
        /// `content_sha256` from `saves export-preview`; changed saves refuse.
        #[arg(long)]
        expected_content: String,
    },
    /// Review using one set of saves from the folder on this device.
    FolderPullPreview {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Existing folder you chose (removable drive, share or synced folder).
        #[arg(long)]
        folder: PathBuf,
        /// `content_sha256` of the saves, from `saves folder-status`.
        #[arg(long)]
        content: String,
        #[command(flatten)]
        choices: SaveImportChoiceArgs,
    },
    /// Use one reviewed set of saves from the folder after confirmation.
    FolderPull {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Existing folder you chose (removable drive, share or synced folder).
        #[arg(long)]
        folder: PathBuf,
        /// `content_sha256` of the saves, from `saves folder-status`.
        #[arg(long)]
        content: String,
        #[command(flatten)]
        choices: SaveImportChoiceArgs,
        /// `preview_sha256` from `saves folder-pull-preview`; changed inputs refuse.
        #[arg(long)]
        expected_preview: String,
        /// Confirm without prompting.
        #[arg(long)]
        yes: bool,
    },
    /// Keep this device's progress and stop offering another set of saves.
    /// The other saves stay in the folder and can still be used later.
    FolderSetAside {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Existing folder you chose (removable drive, share or synced folder).
        #[arg(long)]
        folder: PathBuf,
        /// `content_sha256` of the saves, from `saves folder-status`.
        #[arg(long)]
        content: String,
    },
    /// Import a reviewed portable save file after confirmation.
    Import {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Portable save file made by `saves export`.
        file: PathBuf,
        #[command(flatten)]
        choices: SaveImportChoiceArgs,
        /// `preview_sha256` from `saves import-preview`; changed inputs refuse.
        #[arg(long)]
        expected_preview: String,
        /// Confirm the reviewed import without prompting.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum LibraryCommand {
    /// Show the effective library and whether it came from --library, saved preferences, or default.
    Show,
    /// Open the selected library and report its stable identity and effective location.
    Identity,
    /// Save an existing empty directory or recognizable Portcove library as the host default.
    Set {
        /// Existing empty folder or recognizable library to save as this host's default.
        path: PathBuf,
    },
    /// Clear the saved library, including recovery from malformed or future preferences.
    Reset,
    /// Review restoring metadata and copied content into --library's new or empty root.
    #[command(
        after_help = "Review first: portcove --library <new-or-empty-root> --json library import <metadata.json> <copied-library-folder>\nThen repeat the same inputs with --apply --expected-plan <plan-sha256> from that review. Import does not merge libraries or modify the input backup."
    )]
    Import {
        /// Metadata JSON written by `library export`; contains no payload bytes.
        metadata: PathBuf,
        /// Copied library folder containing the exported content roots; never modified by import.
        content_root: PathBuf,
        /// Apply the reviewed import into --library's new or empty root; requires --expected-plan.
        #[arg(long, requires = "expected_plan")]
        apply: bool,
        /// Plan SHA-256 from this import review; changed metadata or payloads refuse the import.
        #[arg(long, requires = "apply")]
        expected_plan: Option<String>,
    },
    /// Resume an interrupted import using --library <destination>; the input backup remains unchanged.
    ResumeImport,
    /// Retain an incomplete import using --library <destination>; the incomplete destination stays closed and no copied files are deleted.
    AbortImport,
    /// Export metadata without application files, saves, or original sources.
    #[command(
        after_help = "Metadata alone is not a library backup: this export records identities and paths, not payload bytes. Retain a separate copy of the required library content before using library import with that content root. Original game files referenced outside the library stay at their existing paths."
    )]
    Export {
        /// Write metadata to PATH instead of printing it.
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Review a verified copy; applying retains the old directory as a recovery copy.
    #[command(
        after_help = "Review first: portcove --library <original> --json library move <new-directory>\nClose other Portcove clients and finish launch/lifecycle recovery before applying. Then repeat with --apply --expected-plan <plan-sha256> from that review. Original game-file references stay at their original paths."
    )]
    Move {
        /// New directory beneath an existing parent; must not overlap the original library.
        destination: PathBuf,
        /// Apply the reviewed copy; retain the original as a recovery copy.
        #[arg(long, requires = "expected_plan")]
        apply: bool,
        /// Plan SHA-256 from this move review; changed inputs refuse the move.
        #[arg(long, requires = "apply")]
        expected_plan: Option<String>,
    },
    /// Resume an interrupted move using --library <original>, the retained original directory.
    ResumeMove,
    /// Reactivate an unpublished original using --library <original>; refuses after authority publication and copied files remain.
    AbortMove,
}

#[derive(Debug, Subcommand)]
pub(crate) enum PreparationCommand {
    /// Review the installed artifact, registered source, tools and default host setup.
    Plan {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
    },
    /// Prepare a private installation from an unchanged reviewed plan.
    Run {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Exact plan SHA-256 returned by the preceding review; changed inputs refuse the action.
        #[arg(long)]
        expected_plan: String,
        /// Confirm the reviewed action without prompting.
        #[arg(long)]
        yes: bool,
    },
    /// Review the exact private files retained by an interrupted preparation.
    CleanupPlan {
        /// Operation ID from `portcove activity`; inspect its current state before recovery or cancellation.
        operation_id: String,
    },
    /// Remove only the unchanged private files from a reviewed cleanup plan.
    Cleanup {
        /// Operation ID from `portcove activity`; inspect its current state before recovery or cancellation.
        operation_id: String,
        /// Exact preview fingerprint returned by the preceding review; changed inputs refuse the action.
        #[arg(long)]
        expected_preview: String,
        /// Confirm the reviewed action without prompting.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum SourceCommand {
    /// Search only explicitly selected folders and profiles; never registers a candidate.
    #[command(
        after_help = "Choose folders and file profiles explicitly, for example: portcove source discover --root <folder> --profile <profile-id>. Find profile IDs in catalog show PORT_ID. Discovery only reports candidates. Review a selected file with source inbox import PROFILE_ID PATH before applying its returned plan, or deliberately register it in place with source add PROFILE_ID PATH."
    )]
    Discover(SourceDiscoveryArgs),
    /// Open and search Portcove's game-file folder for a file profile.
    Inbox {
        #[command(subcommand)]
        command: SourceInboxCommand,
    },
    /// Manage explicitly selected folders used for catalog-wide game-file discovery.
    Roots {
        #[command(subcommand)]
        command: GameFileRootCommand,
    },
    /// Validate and register a player-owned game file at its current location.
    Add {
        /// Game-file profile ID from `catalog show PORT_ID`; saved profiles appear in `source list`.
        profile_id: String,
        /// Player-owned game file to check and register in place; its bytes are not changed.
        path: PathBuf,
        /// Require the selected file to match this SHA-256 digest.
        #[arg(long)]
        expected_sha256: Option<String>,
    },
    /// Review a new location for the same registered game files; apply only the reviewed plan.
    #[command(
        after_help = "Review first: portcove source relink PROFILE_ID PATH. Repeat those inputs with --apply --expected-plan <plan-sha256> to save only the reviewed new location. The original and replacement game files are not moved or deleted; changed inputs require a fresh review."
    )]
    Relink {
        /// Game-file profile ID whose saved location is changing.
        profile_id: String,
        /// Replacement game-file path to review.
        path: PathBuf,
        /// Save the reviewed new location.
        #[arg(long, requires = "expected_plan")]
        apply: bool,
        /// Exact plan fingerprint returned by the review.
        #[arg(long, requires = "apply")]
        expected_plan: Option<String>,
    },
    /// List registered game-file locations and their profile IDs.
    List,
    /// Inspect saved game files without changing their bytes or saved baseline.
    Inspect {
        /// Game-file profile ID from `catalog show PORT_ID`; saved profiles appear in `source list`.
        profile_id: String,
    },
    /// Recheck a saved registration and review each integration's distinct source requirements.
    Reuse {
        /// Registered game-file profile from `source list`; checks its existing baseline without changing files.
        profile_id: String,
    },
    /// Explicitly refresh route-bound game-file observations for one port on this host.
    Query(SourceQueryArgs),
    /// Recheck registered game files against their saved baselines.
    #[command(
        after_help = "Provide PROFILE_ID or pass --all. Run source list for registered profile IDs. Verification checks the saved game files; it does not replace them or accept changed bytes."
    )]
    Verify(SourceVerifyArgs),
    /// Remove a saved game-file location without deleting the original files.
    Remove {
        /// Game-file profile ID from `catalog show PORT_ID`; saved profiles appear in `source list`.
        profile_id: String,
        /// Confirm forgetting this registration without a prompt.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Args)]
pub(crate) struct SourceQueryArgs {
    /// Catalog port ID; run `portcove catalog list` to find it.
    pub(crate) port_id: String,
    /// Selected setup or launch route whose game-file requirements should be checked.
    #[arg(long, value_enum)]
    pub(crate) route: GameFileQueryRouteArg,
    /// Game release channel: stable, preview or rolling; beta remains a compatibility alias for preview.
    #[arg(long, value_enum, default_value = "stable")]
    pub(crate) channel: ChannelArg,
    /// Validity duration in seconds for the returned game-file observation (1 through 1800); later use rechecks its binding.
    #[arg(long, default_value_t = 300)]
    pub(crate) maximum_age_seconds: u32,
    /// Maximum bytes in one candidate file; larger candidates are not hashed.
    #[arg(long, default_value_t = 2 * 1024 * 1024 * 1024)]
    pub(crate) max_file_bytes: u64,
    /// Maximum total file bytes to hash during this scan or query.
    #[arg(long, default_value_t = 32 * 1024 * 1024 * 1024)]
    pub(crate) max_hash_bytes: u64,
    /// Maximum elapsed milliseconds for this game-file query before it reports incomplete work.
    #[arg(long, default_value_t = 30_000)]
    pub(crate) max_elapsed_ms: u64,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum GameFileQueryRouteArg {
    ManagedInstall,
    ExternalRegistration,
    ManagedLaunch,
    ExternalLaunch,
}

impl From<GameFileQueryRouteArg> for portcove_core::GameFileRouteKind {
    fn from(value: GameFileQueryRouteArg) -> Self {
        match value {
            GameFileQueryRouteArg::ManagedInstall => Self::ManagedInstall,
            GameFileQueryRouteArg::ExternalRegistration => Self::ExternalRegistration,
            GameFileQueryRouteArg::ManagedLaunch => Self::ManagedLaunch,
            GameFileQueryRouteArg::ExternalLaunch => Self::ExternalLaunch,
        }
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum GameFileRootCommand {
    /// List saved folders, including currently unavailable locations.
    List,
    /// Scan every available saved folder against the current catalog.
    Scan(GameFileRootScanArgs),
    /// Read the last completed scan and whether its inputs still match.
    Snapshot,
    /// Read the last scan's recorded matches one page at a time.
    Matches(GameFileRootMatchesArgs),
    /// List the game-file profiles the last scan matched inside one saved folder.
    Profiles {
        /// Saved folder ID from `source roots list`.
        #[arg(long = "root")]
        root_id: String,
    },
    /// List game folders Steam, GOG and Epic installed on this computer; reads only.
    #[command(
        after_help = "Search one with source discover --root PATH --profile PROFILE_ID, or save it with source roots add PATH. Listing never saves a folder, registers files or changes anything in a store's folder."
    )]
    Stores {
        /// Select a known original-file profile for a store bundle's candidate folder.
        #[arg(long = "profile")]
        profile_id: Option<String>,
    },
    /// Save one available folder; adding the same folder again is idempotent.
    Add {
        /// Available folder to remember for future scans; adding it does not register its files.
        path: PathBuf,
    },
    /// Update one saved identity after a mount or folder path changes.
    Relink {
        /// Saved folder ID from `source roots list`; paths alone are not folder identities.
        root_id: String,
        /// Available replacement folder for this saved folder identity.
        path: PathBuf,
    },
    /// Forget one saved folder without changing files, registrations or installs.
    Remove {
        /// Saved folder ID from `source roots list`; paths alone are not folder identities.
        root_id: String,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum GameFileScanMatchKindArg {
    Exact,
    Preliminary,
}

#[derive(Debug, Args)]
pub(crate) struct GameFileRootMatchesArgs {
    /// Exact candidates, or preliminary selections whose validator has not run.
    #[arg(long, value_enum, default_value = "exact")]
    pub(crate) kind: GameFileScanMatchKindArg,
    /// Matches to skip, from an earlier page's next offset.
    #[arg(long, default_value_t = 0)]
    pub(crate) offset: u32,
    /// Matches on this page, 1 to 512.
    #[arg(long, default_value_t = 64)]
    pub(crate) limit: u32,
    /// Only matches inside this saved folder ID from `source roots list`.
    #[arg(long = "root")]
    pub(crate) root_id: Option<String>,
    /// Only matches for this source profile.
    #[arg(long = "profile")]
    pub(crate) profile_id: Option<String>,
    /// Scan ID from an earlier page; a scan replaced since then is refused.
    #[arg(long)]
    pub(crate) scan_id: Option<String>,
}

impl GameFileRootMatchesArgs {
    pub(crate) fn query(self) -> portcove_core::GameFileScanMatchQuery {
        portcove_core::GameFileScanMatchQuery {
            scan_id: self.scan_id,
            kind: match self.kind {
                GameFileScanMatchKindArg::Exact => portcove_core::GameFileScanMatchKind::Exact,
                GameFileScanMatchKindArg::Preliminary => {
                    portcove_core::GameFileScanMatchKind::Preliminary
                }
            },
            offset: self.offset,
            limit: self.limit,
            root_id: self.root_id,
            profile_id: self.profile_id,
        }
    }
}

#[derive(Debug, Args)]
pub(crate) struct GameFileRootScanArgs {
    /// Maximum filesystem entries to inspect; reaching the bound leaves the scan incomplete.
    #[arg(long)]
    pub(crate) max_entries: Option<u32>,
    /// Maximum folder depth below each selected root; deeper content is not scanned.
    #[arg(long)]
    pub(crate) max_depth: Option<u32>,
    /// Maximum bytes in one candidate file; larger candidates are not hashed.
    #[arg(long)]
    pub(crate) max_file_bytes: Option<u64>,
    /// Maximum total file bytes to hash during this scan or query.
    #[arg(long)]
    pub(crate) max_hash_bytes: Option<u64>,
    /// Maximum matching candidates to retain; reaching the bound leaves the scan incomplete.
    #[arg(long)]
    pub(crate) max_candidates: Option<u32>,
}

impl GameFileRootScanArgs {
    pub(crate) fn limits(self) -> portcove_core::SourceDiscoveryLimits {
        source_limits(
            self.max_entries,
            self.max_depth,
            self.max_file_bytes,
            self.max_hash_bytes,
            self.max_candidates,
        )
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum SourceInboxCommand {
    /// Return the core-owned profile folder without changing it.
    Path {
        /// Game-file profile ID from `catalog show PORT_ID`; saved profiles appear in `source list`.
        profile_id: String,
    },
    /// Create the validated profile folder and show it in the system file manager.
    Open {
        /// Game-file profile ID from `catalog show PORT_ID`; saved profiles appear in `source list`.
        profile_id: String,
    },
    /// Scan only one profile folder; never registers an unresolved candidate.
    Scan(SourceInboxScanArgs),
    /// Review or apply a copy, explicit move, or current-location registration.
    #[command(
        after_help = "Review first: portcove source inbox import PROFILE_ID PATH --mode copy. Then repeat the same inputs and mode with --apply --expected-plan <plan-sha256>. Copy keeps the original. Move needs --yes or an interactive confirmation and removes the original only after checked publication. use-current-location saves a reference without copying. A changed file, mode or destination requires another review."
    )]
    Import {
        /// Game-file profile ID from `catalog show PORT_ID`; saved profiles appear in `source list`.
        profile_id: String,
        /// Selected game file to review for the chosen copy, move or current-location mode.
        path: PathBuf,
        /// Copy retains the original; move removes it only after checked publication and confirmation; use-current-location registers it in place.
        #[arg(long, value_enum, default_value_t = SourceImportModeArg::Copy)]
        mode: SourceImportModeArg,
        /// Apply the reviewed action; requires the exact --expected-plan from the preview.
        #[arg(long, requires = "expected_plan")]
        apply: bool,
        /// Exact plan SHA-256 returned by the preceding review; changed inputs refuse the action.
        #[arg(long, requires = "apply")]
        expected_plan: Option<String>,
        /// Confirm deletion of the original after a verified move publication.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum SourceImportModeArg {
    Copy,
    Move,
    UseCurrentLocation,
}

impl From<SourceImportModeArg> for SourceImportMode {
    fn from(value: SourceImportModeArg) -> Self {
        match value {
            SourceImportModeArg::Copy => Self::Copy,
            SourceImportModeArg::Move => Self::Move,
            SourceImportModeArg::UseCurrentLocation => Self::UseCurrentLocation,
        }
    }
}

#[derive(Debug, Args)]
pub(crate) struct SourceInboxScanArgs {
    /// Game-file profile ID from `catalog show PORT_ID`; saved profiles appear in `source list`.
    pub(crate) profile_id: String,
    /// Maximum filesystem entries to inspect; reaching the bound leaves the scan incomplete.
    #[arg(long)]
    pub(crate) max_entries: Option<u32>,
    /// Maximum folder depth below each selected root; deeper content is not scanned.
    #[arg(long)]
    pub(crate) max_depth: Option<u32>,
    /// Maximum bytes in one candidate file; larger candidates are not hashed.
    #[arg(long)]
    pub(crate) max_file_bytes: Option<u64>,
    /// Maximum total file bytes to hash during this scan or query.
    #[arg(long)]
    pub(crate) max_hash_bytes: Option<u64>,
    /// Maximum matching candidates to retain; reaching the bound leaves the scan incomplete.
    #[arg(long)]
    pub(crate) max_candidates: Option<u32>,
}

impl SourceInboxScanArgs {
    pub(crate) fn limits(self) -> portcove_core::SourceDiscoveryLimits {
        source_limits(
            self.max_entries,
            self.max_depth,
            self.max_file_bytes,
            self.max_hash_bytes,
            self.max_candidates,
        )
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum ToolCommand {
    /// Show resolution, source, purpose, and official setup reference for every tool.
    List,
    /// Validate a native executable with the tool's fixed probe before saving it.
    SetPath {
        /// Tool ID from `portcove tool list`, which also shows its supported purpose and setup reference.
        tool_id: String,
        /// Path to the tool executable; its fixed probe must succeed before the path is saved.
        executable_path: PathBuf,
    },
    /// Clear the saved path without changing an environment override or any library.
    ClearPath {
        /// Tool ID from `portcove tool list`, which also shows its supported purpose and setup reference.
        tool_id: String,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum DatCommand {
    /// Show saved DAT files and whether each still matches its saved fingerprint.
    List,
    /// Check a local Logiqx XML DAT file and save a reference to it; the file is not copied.
    Add {
        /// Path to a No-Intro, Redump or other Logiqx XML DAT file.
        path: PathBuf,
    },
    /// Forget a saved DAT file; the file itself is not changed.
    Remove {
        /// DAT ID from `portcove dat list`.
        dat_id: String,
    },
}

#[derive(Debug, Args)]
pub(crate) struct SourceVerifyArgs {
    /// Game-file profile ID from `catalog show PORT_ID`; saved profiles appear in `source list`.
    pub(crate) profile_id: Option<String>,
    /// Check every registered game-file profile instead of one PROFILE_ID.
    #[arg(long, conflicts_with = "profile_id")]
    pub(crate) all: bool,
}

#[derive(Debug, Args)]
pub(crate) struct SourceDiscoveryArgs {
    /// Folder to search; repeat --root for each selected folder. Discovery never registers matches automatically.
    #[arg(long = "root", required = true)]
    pub(crate) roots: Vec<PathBuf>,
    /// Exact file profile to search for; repeat --profile. Find profile IDs with `catalog show PORT_ID`.
    #[arg(long = "profile", required = true)]
    pub(crate) profiles: Vec<String>,
    /// Maximum filesystem entries to inspect; reaching the bound leaves the scan incomplete.
    #[arg(long)]
    pub(crate) max_entries: Option<u32>,
    /// Maximum folder depth below each selected root; deeper content is not scanned.
    #[arg(long)]
    pub(crate) max_depth: Option<u32>,
    /// Maximum bytes in one candidate file; larger candidates are not hashed.
    #[arg(long)]
    pub(crate) max_file_bytes: Option<u64>,
    /// Maximum total file bytes to hash during this scan or query.
    #[arg(long)]
    pub(crate) max_hash_bytes: Option<u64>,
    /// Maximum matching candidates to retain; reaching the bound leaves the scan incomplete.
    #[arg(long)]
    pub(crate) max_candidates: Option<u32>,
}

impl SourceDiscoveryArgs {
    pub(crate) fn request(self) -> portcove_core::SourceDiscoveryRequest {
        portcove_core::SourceDiscoveryRequest {
            roots: self.roots,
            profile_ids: self.profiles,
            limits: source_limits(
                self.max_entries,
                self.max_depth,
                self.max_file_bytes,
                self.max_hash_bytes,
                self.max_candidates,
            ),
        }
    }
}

fn source_limits(
    max_entries: Option<u32>,
    max_depth: Option<u32>,
    max_file_bytes: Option<u64>,
    max_hash_bytes: Option<u64>,
    max_candidates: Option<u32>,
) -> portcove_core::SourceDiscoveryLimits {
    let defaults = portcove_core::SourceDiscoveryLimits::default();
    portcove_core::SourceDiscoveryLimits {
        max_entries: max_entries.unwrap_or(defaults.max_entries),
        max_depth: max_depth.unwrap_or(defaults.max_depth),
        max_file_bytes: max_file_bytes.unwrap_or(defaults.max_file_bytes),
        max_hash_bytes: max_hash_bytes.unwrap_or(defaults.max_hash_bytes),
        max_candidates: max_candidates.unwrap_or(defaults.max_candidates),
    }
}

#[derive(Debug, Args)]
pub(crate) struct InstallArgs {
    /// Catalog port ID to install; run `portcove catalog list` to find it.
    pub(crate) port_id: String,
    /// Release channel: stable (Stable), preview (Preview), or rolling (Rolling); beta is a compatibility alias.
    #[arg(long, value_enum)]
    pub(crate) channel: Option<ChannelArg>,
    /// Override the registered game file for this installation.
    #[arg(long)]
    pub(crate) source: Option<PathBuf>,
    /// Override the registered BIOS file for this installation.
    #[arg(long)]
    pub(crate) bios: Option<PathBuf>,
    /// Place a new install in this folder instead of its saved destination.
    #[arg(long)]
    pub(crate) output_dir: Option<PathBuf>,
    /// Download and check the release without activating it as the current version.
    #[arg(long)]
    pub(crate) stage: bool,
}

#[derive(Debug, Args)]
pub(crate) struct EnsureArgs {
    /// Catalog port ID to use or install; run `portcove catalog list` to find it.
    pub(crate) port_id: String,
    /// Release channel if needed: stable (Stable), preview (Preview), or rolling (Rolling); beta is a compatibility alias.
    #[arg(long, value_enum)]
    pub(crate) channel: Option<ChannelArg>,
    /// Override the source game file used if installation is needed.
    #[arg(long)]
    pub(crate) source: Option<PathBuf>,
    /// Override the BIOS file used if installation is needed.
    #[arg(long)]
    pub(crate) bios: Option<PathBuf>,
    /// Folder for a new install; an existing install is not moved.
    #[arg(long)]
    pub(crate) output_dir: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum OutputCommand {
    /// Show the saved and effective future install folder for one game.
    Show {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
    },
    /// Review a future install folder without changing files or settings.
    Preview {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Omit PATH to preview resetting to the library default.
        path: Option<PathBuf>,
    },
    /// Save a reviewed future install folder. Existing installs are not moved.
    Set {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Future install folder from output preview; current installations remain at their existing paths.
        path: PathBuf,
        /// Exact preview fingerprint returned by the preceding review; changed inputs refuse the action.
        #[arg(long)]
        expected_preview: String,
        /// Confirm the reviewed action without prompting.
        #[arg(long)]
        yes: bool,
    },
    /// Return future installs to the library default. Existing installs are not moved.
    Reset {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Exact preview fingerprint returned by the preceding review; changed inputs refuse the action.
        #[arg(long)]
        expected_preview: String,
        /// Confirm the reviewed action without prompting.
        #[arg(long)]
        yes: bool,
    },
    /// Review or apply relocation of every installed version for one game.
    Move {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// New destination for all retained managed versions; must match the reviewed relocation plan.
        path: PathBuf,
        /// Apply the reviewed action; requires the exact --expected-plan from the preview.
        #[arg(long, requires = "expected_plan")]
        apply: bool,
        /// Exact plan SHA-256 returned by the preceding review; changed inputs refuse the action.
        #[arg(long, requires = "apply")]
        expected_plan: Option<String>,
        /// Confirm the reviewed action without prompting.
        #[arg(long, requires = "apply")]
        yes: bool,
    },
}

#[derive(Debug, Args)]
pub(crate) struct UpdateArgs {
    /// Installed PORT_ID to update, or omit it and pass --all.
    pub(crate) port_id: Option<String>,
    /// Update every eligible installed port instead of one PORT_ID.
    #[arg(long, conflicts_with = "port_id")]
    pub(crate) all: bool,
    /// Override the registered game file for the update.
    #[arg(long)]
    pub(crate) source: Option<PathBuf>,
    /// Override the registered BIOS file for the update.
    #[arg(long)]
    pub(crate) bios: Option<PathBuf>,
    /// Download and check the update without activating it as the current version.
    #[arg(long)]
    pub(crate) stage: bool,
}

#[derive(Debug, Args)]
pub(crate) struct UpdateTargetArgs {
    /// Installed PORT_ID to check or reconcile, or omit it and pass --all.
    pub(crate) port_id: Option<String>,
    /// Use every installed port instead of one PORT_ID.
    #[arg(long, conflicts_with = "port_id")]
    pub(crate) all: bool,
}

#[derive(Debug, Args)]
pub(crate) struct AdoptArgs {
    /// Existing managed installation folder to review.
    pub(crate) path: PathBuf,
    /// Require adoption to resolve to this catalog port ID.
    #[arg(long)]
    pub(crate) port: Option<String>,
    /// Confirm the reviewed copy and registration without prompting; skipped entries remain outside the copy.
    #[arg(long)]
    pub(crate) yes: bool,
}

#[derive(Debug, Subcommand)]
pub(crate) enum LauncherLibraryCommand {
    /// List each app, its matching catalog port and its `adopt` command without changing anything.
    Inspect {
        /// Launcher whose library format to read.
        #[arg(long, value_enum)]
        launcher: LauncherLibraryKind,
        /// Launcher data folder holding apps.json (or legacy games.json) and settings.json.
        data_root: PathBuf,
        /// Use this apps folder instead of the one in settings.json, for example after a move.
        #[arg(long)]
        apps_root: Option<PathBuf>,
    },
    /// Review and copy several matched apps after one confirmation; originals stay unchanged.
    Adopt {
        /// Launcher whose library format to read.
        #[arg(long, value_enum)]
        launcher: LauncherLibraryKind,
        /// Launcher data folder holding apps.json (or legacy games.json) and settings.json.
        data_root: PathBuf,
        /// Use this apps folder instead of the one in settings.json, for example after a move.
        #[arg(long)]
        apps_root: Option<PathBuf>,
        /// Copy only this app, by its launcher name or folder name; repeat for more. Default: every app ready to review.
        #[arg(long = "app")]
        apps: Vec<String>,
        /// Confirm the reviewed batch without prompting; changed apps are held, not copied.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum LauncherLibraryKind {
    /// GitHub Launcher (SirDiabo/GithubLauncher).
    GithubLauncher,
    /// Quiver (tgeorgiadis/quiver-launcher).
    Quiver,
}

impl From<LauncherLibraryKind> for portcove_core::LauncherKind {
    fn from(kind: LauncherLibraryKind) -> Self {
        match kind {
            LauncherLibraryKind::GithubLauncher => Self::GithubLauncher,
            LauncherLibraryKind::Quiver => Self::Quiver,
        }
    }
}

#[derive(Debug, Args)]
pub(crate) struct ExecArgs {
    /// Installed PORT_ID to launch; inspect `status PORT_ID` for readiness.
    pub(crate) port_id: String,
    /// Override the registered game file for this launch.
    #[arg(long)]
    pub(crate) source: Option<PathBuf>,
    /// Caller-known UUID for durable launch observation; a fresh UUID is generated by default.
    #[arg(long)]
    pub(crate) request_id: Option<Uuid>,
    /// Start this disc (1, 2, ...) of a managed multi-disc game and keep it as the game's saved disc; see `status PORT_ID` readiness `selectable_discs`.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    pub(crate) disc: Option<u32>,
    /// Arguments after -- pass unchanged to native games; batch launchers reject caller arguments.
    #[arg(last = true, allow_hyphen_values = true)]
    pub(crate) game_args: Vec<String>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum ChannelCommand {
    /// Save the preferred channel: stable (Stable), preview (Preview), or rolling (Rolling); beta is a compatibility alias.
    Set {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// Game release channel: stable, preview or rolling; beta remains a compatibility alias for preview.
        #[arg(value_enum)]
        channel: ChannelArg,
    },
    /// Review an exact release tag or direct-manifest version for the saved channel.
    ReviewExact {
        /// Catalog port ID from `portcove catalog list`.
        port_id: String,
        /// Exact upstream release tag or manifest version to review on the saved channel.
        version: String,
    },
    /// Save the exact package identified by a current release review.
    Pin {
        /// Catalog port ID from `portcove catalog list`.
        port_id: String,
        /// Exact version used in the matching `portcove channel review-exact` review.
        version: String,
        /// Review SHA-256 from channel review-exact.
        #[arg(long)]
        review_sha256: String,
    },
    /// Clear the saved release pin and follow the current channel.
    Follow {
        /// Catalog port ID from `portcove catalog list`.
        port_id: String,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum PolicyCommand {
    /// Save how to handle game updates when you run update reconciliation.
    Set {
        /// Catalog port ID; run `portcove catalog list` to find it.
        port_id: String,
        /// When you run update reconciliation: notify only, keep a checked update for later, or install eligible updates.
        #[arg(value_enum)]
        policy: PolicyArg,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum SchemaCommand {
    /// Export JSON schemas for CLI input or serialized output.
    Export {
        /// Choose input (default) or output contract shapes.
        #[arg(long, value_enum, default_value = "input")]
        contract: SchemaContract,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum ChannelArg {
    Stable,
    /// Preview releases; beta is a compatibility alias for the same stream.
    #[value(name = "preview", alias = "beta")]
    Beta,
    Rolling,
}

impl From<ChannelArg> for ReleaseChannel {
    fn from(value: ChannelArg) -> Self {
        match value {
            ChannelArg::Stable => Self::Stable,
            ChannelArg::Beta => Self::Beta,
            ChannelArg::Rolling => Self::Rolling,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum PolicyArg {
    Notify,
    Stage,
    Automatic,
}

impl From<PolicyArg> for UpdatePolicy {
    fn from(value: PolicyArg) -> Self {
        match value {
            PolicyArg::Notify => Self::Notify,
            PolicyArg::Stage => Self::Stage,
            PolicyArg::Automatic => Self::Automatic,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use clap::{Command, CommandFactory, Parser};

    use super::{Cli, Commands, ROOT_COMMAND_GROUPS};

    fn assert_help(command: &Command, path: &str) {
        for argument in command
            .get_arguments()
            .filter(|argument| !argument.is_hide_set())
        {
            assert!(
                argument
                    .get_help()
                    .is_some_and(|help| !help.to_string().trim().is_empty()),
                "{path}: argument {} needs purpose and usage help",
                argument.get_id()
            );
        }
        for child in command
            .get_subcommands()
            .filter(|child| !child.is_hide_set() && child.get_name() != "help")
        {
            let child_path = format!("{path} {}", child.get_name());
            assert!(
                child
                    .get_about()
                    .is_some_and(|about| !about.to_string().trim().is_empty()),
                "{child_path}: command needs task help"
            );
            assert_help(child, &child_path);
        }
    }

    #[test]
    fn every_visible_command_and_argument_explains_its_purpose() {
        let mut command = Cli::command();
        command.build();
        assert_help(&command, "portcove");
    }

    #[test]
    fn root_help_groups_every_implemented_command_once() {
        let mut command = Cli::command();
        command.build();
        let visible = command
            .get_subcommands()
            .filter(|child| !child.is_hide_set() && child.get_name() != "help")
            .map(|child| child.get_name())
            .collect::<BTreeSet<_>>();
        let grouped = ROOT_COMMAND_GROUPS
            .iter()
            .flat_map(|(_, names)| names.iter().copied())
            .collect::<Vec<_>>();
        assert_eq!(
            grouped.len(),
            grouped.iter().copied().collect::<BTreeSet<_>>().len(),
            "a command appears in more than one task group"
        );
        assert_eq!(visible, grouped.into_iter().collect());
        let help = command.render_long_help().to_string();
        assert!(help.contains("Manage native game ports from a local Portcove library."));
        assert!(!help.contains("Other commands:"));
        let positions = ROOT_COMMAND_GROUPS
            .iter()
            .map(|(heading, _)| help.find(heading).unwrap())
            .collect::<Vec<_>>();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(help.contains("Human prose is not a parser contract"));
        assert!(help.contains("activity log ACTIVITY_ID"));
    }

    fn help(path: &[&str]) -> String {
        let mut arguments = vec!["portcove"];
        arguments.extend_from_slice(path);
        arguments.push("--help");
        Cli::try_parse_from(arguments)
            .unwrap_err()
            .to_string()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn consequential_help_preserves_review_originals_and_raw_stream_limits() {
        for (path, phrases) in [
            (
                vec!["source", "discover"],
                vec![
                    "never registers",
                    "--root",
                    "--profile",
                    "source inbox import",
                ],
            ),
            (
                vec!["source", "relink"],
                vec!["--expected-plan", "not moved or deleted", "fresh review"],
            ),
            (
                vec!["source", "inbox", "import"],
                vec![
                    "Copy keeps the original",
                    "Move needs --yes",
                    "use-current-location",
                ],
            ),
            (
                vec!["library", "export"],
                vec!["Metadata alone is not a library backup", "payload bytes"],
            ),
            (
                vec!["library", "import"],
                vec!["new or empty", "--expected-plan", "does not merge"],
            ),
            (
                vec!["library", "abort-move"],
                vec!["refuses after authority publication", "copied files remain"],
            ),
            (
                vec!["auth", "set-token"],
                vec![
                    "--non-interactive",
                    "requires --stdin",
                    "PORTCOVE_GITHUB_TOKEN",
                ],
            ),
            (
                vec!["exec"],
                vec![
                    "standard input",
                    "standard output",
                    "standard error",
                    "exit code",
                    "cannot use --json or --jsonl",
                    "unchanged",
                ],
            ),
            (
                vec!["catalog", "trust-key"],
                vec![
                    "64-character",
                    "trusted channel",
                    "release download locations",
                ],
            ),
            (
                vec!["catalog", "update"],
                vec![
                    "fingerprint returned by the preview",
                    "--expected-plan",
                    "not installed game files",
                ],
            ),
        ] {
            let rendered = help(&path);
            for phrase in phrases {
                assert!(
                    rendered.contains(phrase),
                    "{} help lacks {phrase:?}: {rendered}",
                    path.join(" ")
                );
            }
        }
    }

    #[test]
    fn publisher_key_confirmation_does_not_invent_a_plan_requirement() {
        let rendered = help(&["catalog", "trust-key"]);
        assert!(rendered.contains("Confirm trusting this public key without prompting"));
        assert!(rendered.contains("trusted channel"));
        assert!(!rendered.contains("exact-plan"));
        assert!(!rendered.contains("--expected-plan"));
        let artwork = help(&["artwork", "remove-unused"]);
        assert!(!artwork.contains("fingerprint checks"));
    }

    #[test]
    fn grouped_help_keeps_literal_game_arguments_and_review_requirements() {
        let parsed = Cli::try_parse_from([
            "portcove",
            "exec",
            "ship",
            "--",
            "--fullscreen",
            "save 名称",
            "-1",
        ])
        .unwrap();
        let Commands::Exec(arguments) = parsed.command else {
            panic!("wrong command")
        };
        assert_eq!(arguments.game_args, ["--fullscreen", "save 名称", "-1"]);
        assert!(Cli::try_parse_from(["portcove", "library", "move", "new", "--apply"]).is_err());
        assert!(
            Cli::try_parse_from([
                "portcove",
                "source",
                "relink",
                "profile",
                "file",
                "--expected-plan",
                "a"
            ])
            .is_err()
        );
        assert!(Cli::try_parse_from(["portcove", "--json", "--jsonl", "status"]).is_err());
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum GameSettingsCommand {
    /// Inspect retained file locations for an isolated qualification probe.
    #[cfg(feature = "qualification-fixtures")]
    QualificationScope { port_id: String },
    /// Read available settings without changing game configuration.
    List {
        /// Port ID from catalog list for the active managed installation.
        port_id: String,
    },
    /// Review a single typed value or the declared default before applying it.
    Review(GameSettingIntentArgs),
    /// Apply the exact preceding review; stale inputs refuse the change.
    Apply {
        #[command(flatten)]
        intent: GameSettingIntentArgs,
        /// Exact review SHA-256 returned by game-settings review.
        #[arg(long)]
        expected_review: String,
    },
}

#[derive(Debug, Args)]
pub(crate) struct GameSettingIntentArgs {
    /// Port ID for the installation whose settings were read.
    pub(crate) port_id: String,
    /// Configuration file ID returned by game-settings list.
    pub(crate) file_id: String,
    /// Declared setting ID returned by game-settings list.
    pub(crate) setting_id: String,
    /// One JSON scalar, such as 70, true, or a quoted enum choice.
    #[arg(long, conflicts_with = "reset", required_unless_present = "reset")]
    pub(crate) value: Option<String>,
    /// Replace only this key with its retained declared default.
    #[arg(long)]
    pub(crate) reset: bool,
}
