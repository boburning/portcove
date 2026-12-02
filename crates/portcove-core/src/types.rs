use std::{collections::BTreeMap, path::PathBuf, str::FromStr};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{PortcoveError, Result};

/// Durable library identity and its current effective location.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LibraryIdentity {
    /// Opaque identity, preserved by managed moves; not an authentication token.
    pub id: String,
    /// Current location, which may differ from the root originally requested.
    pub root: PathBuf,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Platform {
    WindowsX86_64,
    LinuxX86_64,
    MacosX86_64,
    MacosAarch64,
}

impl Platform {
    pub fn current() -> Result<Self> {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("windows", "x86_64") => Ok(Self::WindowsX86_64),
            ("linux", "x86_64") => Ok(Self::LinuxX86_64),
            ("macos", "x86_64") => Ok(Self::MacosX86_64),
            ("macos", "aarch64") => Ok(Self::MacosAarch64),
            (os, arch) => Err(PortcoveError::unsupported(format!(
                "Portcove does not support host platform {os}/{arch}"
            ))),
        }
    }

    pub fn asset_tokens(self) -> &'static [&'static str] {
        match self {
            Self::WindowsX86_64 => &["windows", "win64", "x64", ".exe", ".msi"],
            Self::LinuxX86_64 => &["linux", "appimage", "x86_64", "amd64"],
            Self::MacosX86_64 => &["macos", "mac", "darwin", "x86_64", "intel"],
            Self::MacosAarch64 => &[
                "macos",
                "mac",
                "darwin",
                "aarch64",
                "arm64",
                "apple-silicon",
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ReleaseChannel {
    Stable,
    Beta,
    Rolling,
}

impl std::fmt::Display for ReleaseChannel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
            Self::Rolling => "rolling",
        })
    }
}

impl FromStr for ReleaseChannel {
    type Err = PortcoveError;

    fn from_str(value: &str) -> Result<Self> {
        match value.to_ascii_lowercase().as_str() {
            "stable" => Ok(Self::Stable),
            "beta" => Ok(Self::Beta),
            "rolling" => Ok(Self::Rolling),
            _ => Err(PortcoveError::usage(format!(
                "unknown release channel: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum UpdatePolicy {
    Notify,
    Stage,
    Automatic,
}

impl std::fmt::Display for UpdatePolicy {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Notify => "notify",
            Self::Stage => "stage",
            Self::Automatic => "automatic",
        })
    }
}

impl FromStr for UpdatePolicy {
    type Err = PortcoveError;

    fn from_str(value: &str) -> Result<Self> {
        match value.to_ascii_lowercase().as_str() {
            "notify" => Ok(Self::Notify),
            "stage" => Ok(Self::Stage),
            "automatic" => Ok(Self::Automatic),
            _ => Err(PortcoveError::usage(format!(
                "unknown update policy: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SupportTier {
    Stable,
    Beta,
    Rolling,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AdapterKind {
    /// Generic managed portable runtime; game-specific setup remains upstream.
    NativePortable,
    LibultrashipPortable,
    N64RecompPortable,
    StagedSourcePortable,
    ReferencedDisc,
    GeneratedCache,
    UpstreamManagedSetup,
    PsxRecompManaged,
}

/// User-facing installation behavior supplied by the catalog. Adapters remain an
/// implementation detail and must not be translated into product copy by clients.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum InstallationMethod {
    PortablePackage,
    PortableRecompilation,
    StagedGameFiles,
    ReferencedDisc,
    GeneratedGameData,
    UpstreamSetup,
    ManagedRecompilation,
    UserPreparedRuntime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SourceVerificationMethod {
    CatalogIdentity,
    UpstreamValidator,
    CatalogRules,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SourceRequirementPresentation {
    pub role: crate::PortSourceRole,
    pub profile_id: String,
    pub label: String,
    pub verification: SourceVerificationMethod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SavesAndSettingsBehavior {
    PortcoveManaged,
    ExternalUserOwned,
}

/// Additive catalog-owned facts intended for user-facing clients. Older catalog
/// documents may omit this object; current embedded definitions provide it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PortPresentation {
    /// Optional inert quality observations. Unknown or malformed recommendation
    /// schemas are retained for compatible readers but never invalidate operations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommendation: Option<serde_json::Value>,
    /// Descriptive display metadata only. This never replaces the port, source,
    /// release or library identity. Explicit original_game metadata owns display grouping.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_game_title: Option<String>,
    /// Optional descriptive implementation methods and dependencies. Malformed or future
    /// content is unavailable as explanation and never changes operation authority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implementation: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_game: Option<OriginalGameIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_label: Option<String>,
    pub installation_method: InstallationMethod,
    pub source_requirements: Vec<SourceRequirementPresentation>,
    pub saves_and_settings: SavesAndSettingsBehavior,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_preparation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_setup: Option<ManualSetupGuide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork: Option<IgdbArtwork>,
    /// Cover for the second game in a combined definition's Discover card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub companion_cover: Option<IgdbArtwork>,
    /// Reviewed constituent-game covers for a multi-game project. Display only.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_collection_covers"
    )]
    pub collection_covers: Option<Vec<IgdbArtwork>>,
    /// Absent legacy metadata may use the directory; an explicit empty list clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<Vec<crate::CatalogMediaAsset>>,
}

/// Reviewed descriptive identity only; port, installation and source authority remain separate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OriginalGameIdentity {
    pub format_version: u32,
    pub id: String,
    pub evidence_urls: Vec<String>,
    /// Empty means editions are not specified; never assume a PC edition.
    pub source_editions: Vec<SourceEdition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceEdition {
    pub id: String,
    pub title: String,
    /// Original source system, distinct from the port's target operating systems.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    pub evidence_urls: Vec<String>,
    /// Reviewed correspondence to an exact Core source identity. An empty list
    /// leaves the edition available for manual browsing only.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "present_verified_sources"
    )]
    pub verified_sources: Vec<OriginalEditionSourceBinding>,
}

/// Exact correspondence to an identity in the reviewed source graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OriginalEditionSourceBinding {
    pub game_id: String,
    pub variant_id: String,
    pub representation_id: String,
}

fn present_verified_sources<'de, D>(
    deserializer: D,
) -> std::result::Result<Vec<OriginalEditionSourceBinding>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let identities = Vec::deserialize(deserializer)?;
    if identities.is_empty() {
        return Err(serde::de::Error::custom(
            "an explicit source binding list needs at least one identity",
        ));
    }
    Ok(identities)
}

impl OriginalEditionSourceBinding {
    pub(crate) fn matches(&self, identity: &crate::SourceIdentity) -> bool {
        self.game_id == identity.game_id
            && self.variant_id == identity.variant_id
            && self.representation_id == identity.representation_id
    }
}

/// Authored instructions only; these steps grant no operation or file authority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ManualSetupGuide {
    pub steps: Vec<ManualSetupStep>,
    pub warnings: Vec<String>,
    /// Reference material, never an instruction to execute a setup action.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<ManualSetupStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ManualSetupStep {
    pub title: String,
    pub instruction: String,
}

impl ManualSetupGuide {
    /// Preserve every paragraph for readers of the original strict guide shape.
    pub fn legacy(&self) -> Self {
        let mut guide = self.clone();
        guide.steps.append(&mut guide.references);
        guide
    }
}

/// Maintainer-reviewed catalog mapping. These public IDs never contain Twitch
/// credentials; the image CDN can serve the mapped cover without an API token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IgdbArtwork {
    pub game_id: u64,
    pub cover_id: u64,
    pub image_id: String,
    pub image_sha256: String,
    pub game_slug: String,
    pub match_kind: IgdbArtworkMatch,
    /// Publisher-observed identity of the implementation repository, under listing format 20.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_github_repository_id: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum IgdbArtworkMatch {
    Port,
    UnderlyingGame,
}

impl AdapterKind {
    pub const ALL: [Self; 8] = [
        Self::NativePortable,
        Self::LibultrashipPortable,
        Self::N64RecompPortable,
        Self::StagedSourcePortable,
        Self::ReferencedDisc,
        Self::GeneratedCache,
        Self::UpstreamManagedSetup,
        Self::PsxRecompManaged,
    ];
}

/// How a managed multi-disc runtime accepts a launch-time disc choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LaunchDiscChoice {
    /// The PSXRecomp runtime reads the 1-based `[disc] selected` entry from
    /// the `settings.toml` beside its player and derives both the mounted disc
    /// and the save-state disc scope from it. Older engines ignore the field
    /// and offer no choice.
    PsxSettingsSelected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeSourceMaterialization {
    N64BigEndian,
    Copy,
    /// Closed, consent-bearing ReGaiden route; older engines reject this value.
    RegaidenGbc,
    GamecubeIso,
    PsxBinCue,
    PsxRawSet,
    Ps2Iso,
    StfsDirectory,
    /// Unpack an Xbox or Xbox 360 disc image into a verified runtime directory.
    XdvdfsDirectory,
    /// Unpack a PS2 or PSP disc image (ISO or CHD) into a verified runtime directory.
    Iso9660Directory,
    /// Apply an exactly identified patch to an exactly identified original from a
    /// file-set source and write the verified patched file; older engines reject this value.
    RomPatch,
    /// Write a raw SNES dump's content without its optional 512-byte copier header,
    /// verified before it replaces the runtime file; older engines reject this value.
    SnesHeaderless,
}

impl RuntimeSourceMaterialization {
    /// Disc file-system read by a disc-image unpacking materialization.
    pub fn disc_image_format(self) -> Option<DiscImageFormat> {
        match self {
            Self::XdvdfsDirectory => Some(DiscImageFormat::Xdvdfs),
            Self::Iso9660Directory => Some(DiscImageFormat::Iso9660),
            _ => None,
        }
    }
}

/// Disc file-system an image is read as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DiscImageFormat {
    Xdvdfs,
    Iso9660,
}

/// Port declaration for a disc image that Portcove unpacks into a runtime
/// directory. Limits and identifiers are evidence-bound; none are inferred.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiscImageProfile {
    pub format: DiscImageFormat,
    /// Explicit bound on the selected image in bytes; at most 16 GiB.
    pub max_image_bytes: u64,
    /// Game identifiers accepted from the disc: the `default.xex`/`default.xbe`
    /// title ID (eight hex digits), the PS2 `SYSTEM.CNF` boot serial or the PSP
    /// `PARAM.SFO` `DISC_ID`. At least one is required.
    pub product_codes: Vec<String>,
}

/// Port binding for an Xbox 360 STFS package that `stfs-directory` extracts. The
/// header facts are compared before anything is extracted, so another game, a title
/// update or downloadable content is refused first. Requires staged-source capability 32.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StfsPackageProfile {
    /// Accepted header content types as eight uppercase hex digits; currently only
    /// `000D0000` (Xbox Live Arcade title).
    pub content_types: Vec<String>,
    /// Accepted header title IDs as eight uppercase hex digits. At least one is required.
    pub title_ids: Vec<String>,
    /// Explicit bound on the selected package in bytes; at most 16 GiB.
    pub max_package_bytes: u64,
}

/// Patch file format applied by the `rom-patch` materialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RomPatchFormat {
    Ips,
    Bps,
    Ups,
}

/// Port declaration for producing a patched runtime file from two members of the
/// port's file-set source. Both inputs are pinned to one exact SHA-256 each; the
/// output is pinned by the port's single `runtime_source_hashes` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RomPatchProfile {
    pub format: RomPatchFormat,
    /// Accepted filenames of the file-set member holding the unmodified original.
    pub original_filenames: Vec<String>,
    /// The one original this patch applies to; also an accepted SHA-256 of its member.
    pub original_sha256: String,
    /// Accepted filenames of the file-set member holding the patch file.
    pub patch_filenames: Vec<String>,
    /// The one reviewed patch file; also an accepted SHA-256 of its member.
    pub patch_sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    #[default]
    File,
    FileSet,
    RelativeFileSet,
    GamecubeDisc,
    PsxDisc,
    UpstreamValidatedDisc,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SourceMemberProfile {
    pub id: String,
    pub label: String,
    pub accepted_filenames: Vec<String>,
    #[serde(default)]
    pub accepted_sha1: Vec<String>,
    #[serde(default)]
    pub accepted_sha256: Vec<String>,
    #[serde(default)]
    pub accepted_crc32: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DiscSourceProfile {
    pub track_counts: Vec<u32>,
    #[serde(default)]
    pub discs: Vec<DiscIdentityProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DiscIdentityProfile {
    pub label: String,
    #[serde(default)]
    pub accepted_sha1: Vec<String>,
    #[serde(default)]
    pub accepted_sha256: Vec<String>,
    #[serde(default)]
    pub accepted_volume_ids: Vec<String>,
    pub track_counts: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SourceProfile {
    pub id: String,
    pub label: String,
    pub accepted_extensions: Vec<String>,
    #[serde(default)]
    pub accepted_sha1: Vec<String>,
    #[serde(default)]
    pub accepted_sha256: Vec<String>,
    #[serde(default)]
    pub kind: SourceKind,
    #[serde(default)]
    pub disc: Option<DiscSourceProfile>,
    #[serde(default)]
    pub members: Vec<SourceMemberProfile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuntimeSourceTarget {
    pub source_filenames: Vec<String>,
    pub destination: String,
    pub materialization: RuntimeSourceMaterialization,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum ReleaseSource {
    #[default]
    Github,
    Gitlab,
    ReviewedForge,
    DirectManifest,
    UserPrepared,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "kebab-case")]
pub enum UpstreamStatus {
    #[default]
    Active,
    Retired,
    Superseded,
    Abandoned,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DirectReleaseSpec {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default)]
    pub published_at: Option<String>,
}

/// Catalog-accepted identity for a runtime the player prepares outside Portcove.
/// Portcove never downloads or owns this package through this route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PreparedRuntimeSettingsContract {
    #[serde(rename = "tfe-dark-forces-v1.22.420")]
    TfeDarkForces122420,
}

/// A reviewed shared write scope, never a caller-selected external path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PreparedSharedPreferencesContract {
    Regaiden041Windows,
    /// Reviewed GB Recompiled roaming preferences and installation-local fallback.
    /// Artifact applicability comes from the retained managed direct release.
    #[serde(rename = "gbrecompiled-windows-v1")]
    GbRecompiledWindowsV1,
    #[serde(rename = "smb1r-1.1-stable-windows")]
    Smb1r11Windows,
}

impl PreparedSharedPreferencesContract {
    pub(crate) const fn minimum_template_version(self) -> u32 {
        match self {
            Self::Regaiden041Windows => 8,
            Self::GbRecompiledWindowsV1 => 19,
            Self::Smb1r11Windows => 10,
        }
    }
}

/// Explicitly accepted account and location; mutable contents are not authority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AcceptedSharedPreferencesBinding {
    pub contract: PreparedSharedPreferencesContract,
    pub account_sid_sha256: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SharedPreferencesReview {
    pub binding: AcceptedSharedPreferencesBinding,
    pub present: bool,
    pub local_fallback_path: Option<PathBuf>,
    pub local_fallback_present: bool,
}

/// Managed local fallback and non-owned account-wide preferences have distinct ownership.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ManagedSharedPreferencesReview {
    pub binding: AcceptedSharedPreferencesBinding,
    pub local_fallback_path: PathBuf,
    pub shared_present: bool,
    pub local_fallback_present: bool,
}

impl ManagedSharedPreferencesReview {
    pub fn write_scope_disclosure(&self) -> String {
        format!(
            "This game can rewrite shared preferences at {}, discard unknown entries and affect other copies in this Windows account. Portcove never owns, moves, backs up, restores or deletes that shared file. If it is unavailable, the game can instead use {}. That local fallback is part of this installation's managed saves and settings.",
            self.binding.path.display(),
            self.local_fallback_path.display()
        )
    }
}

impl SharedPreferencesReview {
    pub fn write_scope_disclosure(&self) -> Result<String> {
        use PreparedSharedPreferencesContract::{
            GbRecompiledWindowsV1, Regaiden041Windows, Smb1r11Windows,
        };
        match (self.binding.contract, self.local_fallback_path.as_ref()) {
            (Regaiden041Windows | GbRecompiledWindowsV1, Some(fallback))
                if !fallback.as_os_str().is_empty() =>
            {
                Ok(format!(
                    "This game can rewrite shared preferences at {}, discard unknown entries and affect other runtime copies in this Windows account. If that location is unavailable, it can instead rewrite {}. Portcove does not own, migrate, back up, restore or delete these files.",
                    self.binding.path.display(),
                    fallback.display()
                ))
            }
            (Smb1r11Windows, None) if !self.local_fallback_present => Ok(format!(
                "This game uses the shared directory {} for original game files, settings, saves and custom data. Other copies in this Windows account use the same data. The game can regenerate or trash generated caches and prune its logs. This route accepts only vanilla BaseAssets; custom levels and autosaves, blueprints, custom characters and extra resource packs require manual relocation before use. Portcove refuses these inputs without changing them. Portcove does not seed, own, migrate, back up, restore or delete this directory or its files.",
                self.binding.path.display()
            )),
            _ => Err(PortcoveError::verification(
                "inconsistent shared write scope review",
            )),
        }
    }
}

impl<'de> Deserialize<'de> for SharedPreferencesReview {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            binding: AcceptedSharedPreferencesBinding,
            present: bool,
            local_fallback_path: Option<PathBuf>,
            local_fallback_present: bool,
        }
        let fields = Fields::deserialize(deserializer)?;
        let value = Self {
            binding: fields.binding,
            present: fields.present,
            local_fallback_path: fields.local_fallback_path,
            local_fallback_present: fields.local_fallback_present,
        };
        value
            .write_scope_disclosure()
            .map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

/// Who admitted the executable bytes. User selection grants execution intent,
/// never curated package authenticity or ownership of the selected files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ExternalRuntimeTrust {
    #[default]
    AcceptedPackage,
    UserSelected,
}

impl ExternalRuntimeTrust {
    pub fn is_accepted_package(&self) -> bool {
        *self == Self::AcceptedPackage
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UserSelectedLaunch {
    /// Individual arguments passed directly to the selected native executable.
    /// No shell, scripts, environment overrides or hooks are interpreted.
    pub arguments: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct UserPreparedRuntimeSpec {
    #[serde(
        default,
        skip_serializing_if = "ExternalRuntimeTrust::is_accepted_package"
    )]
    pub trust: ExternalRuntimeTrust,
    pub version: String,
    pub archive_name: String,
    pub archive_size: u64,
    pub archive_sha256: String,
    pub executable: String,
    /// Digest of the bounded, sorted immutable file inventory after extraction.
    pub immutable_tree_sha256: String,
    #[serde(default)]
    pub source_argument_extension: Option<String>,
    /// Bind an authenticated relative-file-set directory through source_environment.
    /// This does not materialize archives or authorize writes to the source.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub source_directory_environment: bool,
    /// Opt in to a library-private directory through the port's reviewed environment binding.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub library_user_data: bool,
    #[serde(default)]
    pub mutable_paths: Vec<String>,
    /// Regular, single-link mutable selectors that must remain present before launch.
    /// Contents remain player-owned and are never frozen or seeded by registration.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_mutable_files: Vec<String>,
    /// Read-only, version-scoped source-selection semantics; never seeds settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_contract: Option<PreparedRuntimeSettingsContract>,
    /// Explicit consent to the exact runtime's non-owned, shared preferences.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_preferences: Option<PreparedSharedPreferencesContract>,
}

/// Reviewed same-target Windows ZIP families. The GitHub tag commit fills the
/// seven-hex filename slot between the numeric release and the chosen suffix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewedPackageChoicesV2 {
    pub repository_id: u64,
    pub prefix: String,
    pub choices: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuntimePolicyArtifact {
    pub version: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReleaseSpec {
    /// Core-owned fixed original-driven recipes, distinct from downloaded executables.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub managed_build: BTreeMap<Platform, crate::CartridgeBuildRecipe>,
    /// Inert exact-byte proposal records; runtime authority is separately admitted.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub curated: BTreeMap<Platform, crate::CuratedAcquisitionRecord>,
    #[serde(default)]
    pub provider: ReleaseSource,
    #[serde(default)]
    pub repository: String,
    #[serde(default)]
    pub rolling_tag: Option<String>,
    /// Reviewed prefixes belonging to other streams, scoped to a managed GitHub platform.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub github_other_stream_tag_prefixes: BTreeMap<Platform, Vec<String>>,
    #[serde(default)]
    pub asset_hints: BTreeMap<Platform, Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_package_choices_v2: Option<ReviewedPackageChoicesV2>,
    /// Native8: select the checked TAR.XZ player archive on Linux x86-64.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub linux_tar_xz: bool,
    // Native26 also uses this field for reviewed Mac app bundles. The
    // declaration keeps its existing transport schema description.
    /// GeneratedCache3: select a checked TAR.XZ player archive on the declared Mac routes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tar_xz_platforms: Vec<Platform>,
    /// Native13: the package relies on in-archive file links, which extraction writes as
    /// regular copies of the files they name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archive_file_links: bool,
    /// Native22, Libultraship4 or GeneratedCache2 (by adapter): after extraction on a Unix platform, grant
    /// execute permission to the declared executable only when it verifies as a binary for
    /// that platform. The publisher's own executable bit, when present, is never changed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub grant_declared_executable: bool,
    #[serde(default)]
    pub direct: BTreeMap<Platform, DirectReleaseSpec>,
    #[serde(default)]
    pub user_prepared: BTreeMap<Platform, UserPreparedRuntimeSpec>,
    /// GitHub accounts a maintainer reviewed and accepted as uploaders of this
    /// project's release packages, in addition to the repository owner, the
    /// project's own Actions automation and its established uploaders. Matched by
    /// numeric account ID; the login records what was reviewed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accepted_uploaders: Vec<AcceptedUploader>,
}

/// One reviewed GitHub release uploader. The numeric ID is stable across login
/// renames; a freed login re-registered by another account does not match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AcceptedUploader {
    pub id: u64,
    pub login: String,
}

impl ReleaseSpec {
    pub(crate) fn github_stream_exclusions(&self, platform: Platform) -> &[String] {
        self.github_other_stream_tag_prefixes
            .get(&platform)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub(crate) fn validate_github_streams(&self, platforms: &[Platform]) -> crate::Result<()> {
        for (platform, prefixes) in &self.github_other_stream_tag_prefixes {
            let mut seen = std::collections::BTreeSet::new();
            if self.provider != ReleaseSource::Github
                || !platforms.contains(platform)
                || self.curated.contains_key(platform)
                || prefixes.is_empty()
                || prefixes.len() > 8
                || prefixes.iter().any(|prefix| {
                    prefix.len() < 3
                        || prefix.len() > 64
                        || !prefix.ends_with('-')
                        || !prefix
                            .bytes()
                            .next()
                            .is_some_and(|byte| byte.is_ascii_lowercase())
                        || !prefix.bytes().all(|byte| {
                            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
                        })
                        || !seen.insert(prefix)
                        || self
                            .rolling_tag
                            .as_ref()
                            .is_some_and(|tag| tag.starts_with(prefix))
                })
            {
                return Err(crate::PortcoveError::verification(
                    "invalid managed GitHub release stream exclusions",
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn requires_tar_xz(&self, platform: Platform) -> bool {
        (self.linux_tar_xz && platform == Platform::LinuxX86_64)
            || self.tar_xz_platforms.contains(&platform)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PersistentFilePattern {
    pub prefix: String,
    pub suffix: String,
    /// Match the concatenated prefix and suffix as well as names with an interior.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_empty_middle: bool,
}

/// A declared upstream limitation, checked by Core rather than left to the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WindowsRuntimePathPolicy {
    PrintableAsciiMaxPath,
    /// Legacy relative file access; no restriction on the character repertoire.
    RelativeFileMaxPath,
}

/// Closed initialization recipes, never catalog-supplied scripts or file contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ManagedInitialization {
    #[serde(rename = "tfe-dark-forces-v1.22.420")]
    TfeDarkForces122420,
    #[serde(rename = "tfe-dark-forces-portable-v1")]
    TfeDarkForcesPortableV1,
    #[serde(rename = "chocolate-family-portable-v1")]
    ChocolateFamilyPortableV1,
}

/// Closed handling of runtime-owned host credentials, never a catalog exclusion DSL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum RuntimeDataPolicy {
    #[serde(rename = "racewave46-v1.0.0-windows")]
    Racewave46V100Windows,
    #[serde(rename = "version-local-retroachievements-v1")]
    VersionLocalRetroAchievementsV1,
}

/// Closed upstream profile resolution for managed portable players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ExternalProfilePolicy {
    DuneDynastyAllegroV1,
    Fheroes2V1,
    Openrct2MacV1,
    RecompAppimageV1,
    OpenmohaaUnixV1,
    IronwailLinuxV1,
    VkquakeLinuxV1,
    CorsixthLinuxV1,
    OpenlocoUnixV1,
    JgrppLinuxV1,
    OpengladMacV1,
    Z2rsDesktopV1,
    RecompDirectV1,
    Doom3LinuxV1,
    OpenjkUnixV1,
    EndlessSkyDesktopV1,
    OpenomfLinuxV1,
    VcmiWindowsV1,
}

/// Preserve complete mod package versions without replacing packaged defaults.
/// This grants neither executable trust nor mod/save compatibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ModPackagePolicy {
    VersionedPackagesV1,
}

/// Reviewed conventional data shared by compatible runtimes. Every other
/// persistent object remains bound to its producing archive, including unknown
/// children of a declared directory. This does not rewind data on rollback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArchiveDataCompatibilityV1 {
    pub contract_id: String,
    pub shared_paths: Vec<String>,
    /// Player progress that cannot move to a different producing archive.
    pub build_specific_progress_paths: Vec<String>,
}

/// One finite reviewed predecessor admission, separate from data layout identity.
/// It never redefines that runtime's original source or execution contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArchiveDataTransitionV1 {
    pub predecessor_archive_sha256: String,
    pub creating_contract_sha256: String,
}

/// Native mod admission bound to a reviewed upstream runtime and platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModLoaderBinding {
    pub contract: crate::LoaderContractRef,
    pub repository: String,
    pub minimum_version: String,
    pub settings_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_game: Option<String>,
    pub platforms: Vec<Platform>,
    /// Exact retained package identities reviewed for this loader. These facts
    /// narrow loader use; they do not select, admit or download an artifact.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reviewed_artifacts: BTreeMap<Platform, ModLoaderArtifact>,
    /// SHA-256 of the canonical immutable path, size and SHA-256 inventory
    /// from independently reviewed packages of this loader on each platform.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reviewed_payload_sha256: BTreeMap<Platform, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_repository_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModLoaderArtifact {
    pub tag: String,
    pub identity: ArtifactIdentity,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PortDefinition {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub project_url: String,
    pub support_tier: SupportTier,
    pub channels: Vec<ReleaseChannel>,
    pub platforms: Vec<Platform>,
    #[serde(default)]
    pub automated_tested_platforms: Vec<Platform>,
    #[serde(default)]
    pub manually_validated_platforms: Vec<Platform>,
    pub adapter: AdapterKind,
    pub release: ReleaseSpec,
    #[serde(default)]
    pub bundled_runtime: BTreeMap<Platform, BundledRuntime>,
    #[serde(default)]
    pub source_profile: Option<String>,
    #[serde(default)]
    pub bios_source_profile: Option<String>,
    #[serde(default)]
    pub executable_hints: BTreeMap<Platform, Vec<String>>,
    #[serde(default)]
    pub persistent_paths: Vec<String>,
    #[serde(default)]
    pub persistent_file_patterns: Vec<PersistentFilePattern>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_data_compatibility_v1: Option<ArchiveDataCompatibilityV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_data_transition_v1: Option<ArchiveDataTransitionV1>,
    #[serde(default)]
    pub runtime_mutable_paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runtime_mutable_file_patterns: Vec<PersistentFilePattern>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows_runtime_path_policy: Option<WindowsRuntimePathPolicy>,
    /// Native5: dedicated entry-owned data directory used for Windows TEMP/TMP.
    /// The upstream process must preserve the reviewed working directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows_temp_directory: Option<String>,
    #[serde(default)]
    pub portable_marker: bool,
    /// Native19: create this empty file beside the launch working directory only when it
    /// is missing. For engines whose portable mode is keyed on a named file that is also
    /// their configuration, so it must be a declared persistent path and is never reset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portable_marker_file: Option<String>,
    /// Native25: keep the Linux player's portable profile in this declared
    /// directory beside the executable, creating it when absent before Play.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux_portable_data_directory: Option<String>,
    /// Seed D3D12 only for a fresh Windows N64 portable runtime; never replace settings.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub n64_windows_initial_d3d12: bool,
    /// Keep a reviewed N64 package's runtime and data beside its selected player,
    /// including when upstream changes the outer archive wrapper name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub n64_runtime_at_executable_parent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_initialization: Option<ManagedInitialization>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_data_policy: Option<RuntimeDataPolicy>,
    /// Native9: check the external roots selected by the final game environment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_profile_policy: Option<ExternalProfilePolicy>,
    /// Official Shipwright Windows portable packages write player data in their working directory.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub windows_shipwright_persistence: bool,
    /// Reviewed Windows tracked handoff: the game can restart into a successor
    /// from its own process tree, so the session also waits for job members
    /// whose image lies in the install root. Without it, the original process
    /// is the whole session.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub windows_tracked_handoff: bool,
    /// An immutable library shipped beside the selected Linux executable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux_packaged_library: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_package_policy: Option<ModPackagePolicy>,
    /// Optional, release-bound editable configuration. Retained installations
    /// keep the exact declaration; today's catalog never grants edits to them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_settings: Option<crate::GameSettingsContract>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_shared_preferences: Option<PreparedSharedPreferencesContract>,
    /// Reviewed engine save identifier used only to bound managed GB save paths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_shared_preferences_save_id: Option<String>,
    /// Exact reviewed packages using this existing managed runtime behavior.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_runtime_applies_to: Option<Vec<RuntimePolicyArtifact>>,
    #[serde(default)]
    pub source_environment: Option<String>,
    #[serde(default)]
    pub user_data_environment: Option<String>,
    #[serde(default)]
    pub launch_environment: BTreeMap<String, String>,
    #[serde(default)]
    pub launch_arguments: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_launch_contract_v1: Option<crate::ReviewedLaunchContractV1>,
    #[serde(default)]
    pub runtime_subdirectory: Option<String>,
    /// Per-platform runtime subdirectories for packages whose wrapper folder is named differently
    /// on each platform; a listed platform replaces `runtime_subdirectory`. Requires
    /// n64-recomp-portable capability 6.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub runtime_subdirectory_by_platform: BTreeMap<Platform, String>,
    #[serde(default)]
    pub runtime_source_filename: Option<String>,
    #[serde(default)]
    pub runtime_source_materialization: Option<RuntimeSourceMaterialization>,
    #[serde(default)]
    pub runtime_source_hashes: BTreeMap<String, String>,
    /// Required by, and only valid with, the disc-image unpacking
    /// materializations: image kind, size bound and accepted game identifiers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_disc_image: Option<DiscImageProfile>,
    /// Only valid with the `stfs-directory` materialization: accepted header title IDs
    /// and content types and a size bound, checked before extraction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_stfs_package: Option<StfsPackageProfile>,
    /// Required by, and only valid with, the `rom-patch` materialization: the
    /// patch format and the exact original and patch members it combines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_rom_patch: Option<RomPatchProfile>,
    /// A disc-image source that is offered but not required: with none registered the
    /// game is not blocked and the runtime and its persistent files are left as they are;
    /// when one is registered it is unpacked as for a required source. Only valid with a
    /// disc-image materialization.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional_game_source: bool,
    #[serde(default)]
    pub runtime_source_set: Vec<RuntimeSourceTarget>,
    /// Reviewed way a managed multi-disc runtime accepts the disc to start.
    /// Without it, Portcove offers no disc choice at launch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch_disc_choice: Option<LaunchDiscChoice>,
    #[serde(default)]
    pub launch_from_install_root: bool,
    #[serde(default)]
    pub setup_executable_hints: BTreeMap<Platform, Vec<String>>,
    #[serde(default)]
    pub setup_arguments: Vec<String>,
    #[serde(default)]
    pub setup_marker: Option<String>,
    #[serde(default)]
    pub setup_output_paths: Vec<String>,
    #[serde(default)]
    pub upstream_status: UpstreamStatus,
    /// An explicit review of an active project. Older serialized definitions
    /// defaulted to Active, so that value alone cannot prove a declaration.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub upstream_active_reviewed: bool,
    /// Provider coordinates reviewed alongside the existing mod loader contract.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_provider_bindings: Option<Vec<crate::ModProviderBinding>>,
    /// A local selection once replaced the compiled provider mapping.
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) legacy_mod_provider_held: bool,
    /// Catalog-declared mod sources and the authority each one carries. None
    /// of them can install: install authority comes only from
    /// `mod_provider_bindings`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mod_sources: Vec<crate::ModSource>,
    /// Versioned native loader facts admitted with this exact definition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_loader: Option<ModLoaderBinding>,
    /// Catalog-owned containment for a managed route whose current upstream
    /// release still matches its selector but changed reviewed behavior.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_acquisition_hold: Option<ManagedAcquisitionHold>,
    /// Bounded fingerprint of the reviewed package layout for each platform. A
    /// release that still matches the asset selector but extracts to a different
    /// layout is held for review instead of installing as an ordinary update.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reviewed_package_layouts: BTreeMap<Platform, ReviewedPackageLayout>,
    /// Alternate full layouts for exact independently resolved GitHub artifacts.
    /// They never select a package or authorize an acquisition.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reviewed_predecessor_package_layouts_v1:
        BTreeMap<Platform, Vec<ReviewedPredecessorPackageLayout>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presentation: Option<PortPresentation>,
}

impl PortDefinition {
    pub(crate) fn reviewed_package_format(
        &self,
        platform: Platform,
    ) -> Option<crate::PackageFormat> {
        self.reviewed_launch_contract_v1
            .as_ref()?
            .package_format
            .get(&platform)
            .copied()
    }

    pub(crate) fn reviewed_asset_rules(&self, platform: Platform) -> Option<&crate::AssetRules> {
        self.reviewed_launch_contract_v1
            .as_ref()?
            .asset_rules
            .get(&platform)
    }

    pub(crate) fn reviewed_launch_values(
        &self,
        platform: Platform,
    ) -> Option<&crate::LaunchValues> {
        self.reviewed_launch_contract_v1
            .as_ref()?
            .launch
            .get(&platform)
    }

    /// Catalog-authored upstream state, independent of repository observations.
    pub fn declared_upstream_status(&self) -> Option<UpstreamStatus> {
        (self.upstream_status != UpstreamStatus::Active || self.upstream_active_reviewed)
            .then_some(self.upstream_status)
    }

    /// The runtime subdirectory that applies to `platform`: its own entry, else the default.
    pub fn runtime_subdirectory_for(&self, platform: Platform) -> Option<&str> {
        self.runtime_subdirectory_by_platform
            .get(&platform)
            .or(self.runtime_subdirectory.as_ref())
            .map(String::as_str)
    }

    /// Whether any platform declares a runtime subdirectory.
    pub fn declares_runtime_subdirectory(&self) -> bool {
        self.runtime_subdirectory.is_some() || !self.runtime_subdirectory_by_platform.is_empty()
    }
}

/// The parts of an extracted package whose change signals changed runtime
/// behavior: its top-level directories and every program or script (`.exe`,
/// `.appimage`, `.bat`, `.cmd`, `.ps1`, `.sh`, `.msi`, `.jar`, `.vbs`, `.lnk`, or
/// an executable mode bit on non-Windows packages). A single wrapper directory
/// (for example a versioned folder name) is looked through. Names and paths are
/// compared case-insensitively. Plain data files, documentation and libraries
/// (including DLLs) are not fingerprinted and may change between releases.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewedPackageLayout {
    /// Exclude verified macOS shared libraries from this fingerprint.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignore_verified_macos_libraries: bool,
    /// Classify Linux executable-mode files by content: only files starting
    /// with an ELF or `#!` header count, and verified ELF shared libraries do not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub classify_linux_programs_by_format: bool,
    /// Lowercase top-level directory names of the package root, sorted.
    pub directories: Vec<String>,
    /// Lowercase package-relative paths (with `/`) of every program or script at
    /// any depth, sorted.
    pub executables: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewedPredecessorPackageLayout {
    pub repository_id: u64,
    pub release_id: u64,
    pub asset_id: u64,
    pub tag: String,
    pub channel: ReleaseChannel,
    pub artifact: ArtifactIdentity,
    pub layout: ReviewedPackageLayout,
}

/// Holds fresh managed acquisition and adoption for one route. Installed copies
/// keep their retained definition; only the listed reviewed artifacts may still
/// be activated or recovered.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ManagedAcquisitionHold {
    /// Player-facing explanation for refused Install and Update.
    pub reason: String,
    /// Player-facing explanation for a refused staged activation.
    pub activation_reason: String,
    /// Exact reviewed artifacts whose activation remains permitted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviewed_artifacts: Vec<ReviewedHoldArtifact>,
    /// Exact artifacts unavailable for acquisition or staged activation. An
    /// empty list preserves the route-wide acquisition hold.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excluded_artifacts: Vec<ReviewedHoldArtifact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewedHoldArtifact {
    pub version: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CatalogDocument {
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_catalog: Option<crate::SourceCatalog>,
    /// Core-owned schema-1 compatibility projection. Schema-2 input may omit it;
    /// when present it must equal the deterministic projection from `source_catalog`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_profiles: Vec<SourceProfile>,
    pub ports: Vec<PortDefinition>,
}

/// A present `funding_urls` key must hold a list: an explicit `null` is refused
/// rather than read as absent, because earlier strict readers refuse the key itself.
fn present_funding_urls<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Vec::<String>::deserialize(deserializer).map(Some)
}

// An older directory reader rejects the key even when its array is empty.
fn present_listing_mod_portals<'de, D>(
    deserializer: D,
) -> std::result::Result<Vec<crate::ListingModPortal>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let portals = Vec::deserialize(deserializer)?;
    if portals.is_empty() {
        return Err(serde::de::Error::custom(
            "listing mod portals must be omitted when empty",
        ));
    }
    Ok(portals)
}

fn present_collection_covers<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Vec<IgdbArtwork>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let covers = Vec::<IgdbArtwork>::deserialize(deserializer)?;
    if !(1..=4).contains(&covers.len()) {
        return Err(serde::de::Error::custom(
            "a cover collection needs one to four members",
        ));
    }
    Ok(Some(covers))
}

/// Descriptive project information. A listing never grants managed installation,
/// executable selection, source access or ownership of an external directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PortListing {
    pub id: String,
    /// Inert optional advisory envelope. Invalid/future content is unavailable as advice,
    /// never an acquisition restriction or an operation grant. Requires listing format 7.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatibility: Option<serde_json::Value>,
    /// Accepted descriptive observation, never a package or execution grant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_observation: Option<ListingUpstreamObservation>,
    /// Labeled GitHub stars of this listing's own project repository (format 22).
    /// Never a quality, release, admission or recommendation input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_popularity: Option<ListingProjectPopularity>,
    /// The listing's own GitHub project states in a reviewed README line that the
    /// port supports mods, and no mod website is known (format 23). An
    /// explanation only: it grants no website, browse, install or folder action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_mod_support: Option<ListingUpstreamModSupport>,
    /// Authored exception takes precedence over observations only with this reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub availability_override_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_maintenance: Option<ListingReleaseMaintenance>,
    pub name: String,
    pub summary: String,
    pub project_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_game_title: Option<String>,
    /// Optional descriptive implementation methods and dependencies. Malformed or future
    /// content is unavailable as explanation and never changes operation authority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implementation: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_game: Option<OriginalGameIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue_number: Option<u64>,
    /// The UTC date (`YYYY-MM-DD`) this listing was first added to the directory.
    /// Descriptive only: it orders a "Recently added" view and grants nothing.
    /// Requires listing format 9.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listed_at: Option<String>,
    /// Reviewed pages where the upstream developers accept funding, normally taken
    /// from the project's `FUNDING.yml` at authoring time. Descriptive only: public
    /// HTTPS links that grant nothing. Requires listing format 10; when present it
    /// is never empty, so an earlier strict reader never meets an inert empty key.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_funding_urls"
    )]
    pub funding_urls: Option<Vec<String>>,
    /// Reviewed community links for this listing. Requires listing format 16.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "present_listing_mod_portals"
    )]
    pub mod_portals: Vec<crate::ListingModPortal>,
    /// Exact official definition to check from this listing. It confers no
    /// acquisition or runtime ownership and requires listing format 18.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub official_setup_id: Option<String>,
    /// Empty means unknown; it is not an execution compatibility declaration.
    #[serde(default)]
    pub platforms: Vec<Platform>,
    #[serde(default)]
    pub availability: ListingAvailability,
    /// Legacy projection of `restrictions` for older readers: the explanation
    /// of the first hold naming Download. It grants nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_block_reason: Option<String>,
    /// Typed acquisition restrictions. Requires listing format 14.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restrictions: Vec<crate::AcquisitionRestriction>,
    /// Advisory literal filename hints for an upstream-owned download. They do
    /// not authenticate a package or grant installation/execution ownership.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub download_asset_hints: BTreeMap<Platform, Vec<String>>,
    /// Initial self-service release choice only; never the installed update policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_download_channel: Option<ReleaseChannel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_setup: Option<ManualSetupGuide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork: Option<IgdbArtwork>,
    /// Display samples of a project's constituent games. Requires listing format 11.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_collection_covers"
    )]
    pub collection_covers: Option<Vec<IgdbArtwork>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media: Vec<crate::CatalogMediaAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListingReleaseMaintenance {
    pub reason: String,
    pub reconsider_when: String,
    /// Derived from accepted direct contracts, not independently maintained versions.
    pub pinned_releases: Vec<ListingPinnedRelease>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListingPinnedRelease {
    pub platform: Platform,
    pub version: String,
    pub published_at: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ListingObservationStatus {
    Complete,
    Incomplete,
    Unavailable,
    Failed,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListingUpstreamObservation {
    pub provider: String,
    pub repository: String,
    pub repository_id: Option<u64>,
    pub status: ListingObservationStatus,
    pub attempted_at: String,
    pub observed_at: Option<String>,
    pub fresh_until: Option<String>,
    pub facts_sha256: Option<String>,
    pub release_limit: usize,
    pub releases: Vec<ListingObservedRelease>,
}
/// Repository interest observed separately from release facts. Absence means
/// unknown; `stargazers: Some(0)` is a real zero. A `held` identity carries no
/// count, and an `unavailable` attempt can keep the last-good count with its
/// original clock, which a reader shows as stale after `fresh_until`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListingProjectPopularity {
    pub provider: ListingPopularityProvider,
    /// Stable provider identity; the count belongs to this exact repository.
    pub repository_id: Option<u64>,
    /// Current canonical `owner/name`, which may differ after a same-ID rename.
    pub repository: String,
    pub status: ListingPopularityStatus,
    pub stargazers: Option<u64>,
    pub attempted_at: String,
    /// Last successful read or conditional revalidation.
    pub observed_at: Option<String>,
    pub fresh_until: Option<String>,
}

/// Where the upstream project said it supports mods, and when the README lane
/// last saw that statement. A listing carries this or mod websites, never both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListingUpstreamModSupport {
    pub provider: ListingPopularityProvider,
    /// Stable provider identity of the listing's own project repository.
    pub repository_id: u64,
    /// Current canonical `owner/name`.
    pub repository: String,
    /// The README the provider served, by path and Git blob.
    pub readme_path: String,
    pub readme_blob_sha: String,
    /// 1-based line holding the reviewed statement in that blob.
    pub line: u32,
    /// SHA-256 of the normalized statement line.
    pub statement_sha256: String,
    pub observed_at: String,
    pub fresh_until: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ListingPopularityProvider {
    Github,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ListingPopularityStatus {
    Observed,
    Unavailable,
    Held,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListingObservedRelease {
    pub id: crate::CatalogDownloadReleaseId,
    pub version: String,
    pub release_url: String,
    pub published_at: String,
    pub provider_prerelease: bool,
    pub assets_complete: bool,
    pub assets: Vec<ListingObservedAsset>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListingObservedAsset {
    /// Descriptive authored filename hints, never execution capabilities.
    pub platform_hints: Vec<Platform>,
    pub id: u64,
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Provider-reported claim; this does not verify downloaded bytes.
    pub sha256: Option<String>,
}

/// A dated discovery fact, not a managed support or artifact admission decision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ListingAvailability {
    #[default]
    Unknown,
    Packages,
    SourceOnly,
    Unavailable,
}

/// Independently versioned directory projection. Format 2 can restrict fresh
/// downloads; format 3 adds game/edition identity; format 4 adds inert observations
/// and reason-bearing display overrides/maintenance. No format grants operations.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogListingDocument {
    pub format_version: u32,
    pub listings: Vec<PortListing>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ListingAction {
    AttachExisting,
    RelinkExisting,
    Launch,
    RemoveRegistration,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ListingActionAssessment {
    pub action: ListingAction,
    pub allowed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PortListingStatus {
    pub port_id: String,
    /// Canonical listing represented by this retained local registration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_port_id: Option<String>,
    pub status: PortStatus,
    pub actions: Vec<ListingActionAssessment>,
    /// Optional inert read model; absence cannot suppress an independently allowed action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<crate::PortCapabilityReport>,
    /// Explicit saved Library entry, independent of any installation or registration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_membership: Option<crate::LibraryMembership>,
    /// The download hold that applies on this device, for presentation. The
    /// download offer and the download itself repeat every check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_hold: Option<crate::DownloadHoldSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SourceRecord {
    pub profile_id: String,
    pub path: PathBuf,
    pub sha256: String,
    pub size: u64,
    pub storage_sha256: String,
    pub storage_size: u64,
    pub updated_at: i64,
    /// Versioned facts observed when this registration was created. Legacy rows and
    /// metadata omit this field rather than guessing a schema-2 variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_identity: Option<crate::ObservedSourceIdentity>,
}

/// A reviewed original edition for one port using the verified source profile.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct VerifiedOriginalEdition {
    pub port_id: String,
    pub original_game_id: String,
    pub source_edition_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SourceVerification {
    pub profile_id: String,
    pub path: PathBuf,
    pub sha256: String,
    pub size: u64,
    pub storage_sha256: String,
    pub storage_size: u64,
    pub registered_at: i64,
    pub verified_at: i64,
    /// Complete current inspection under API schema 33. This is read-only and
    /// never replaces the registration baseline.
    pub inspection: crate::SourceInspectionReport,
}

/// Current relationship between a registered source path and its saved storage identity.
/// `Current` means the bytes are unchanged since registration; it does not strengthen the
/// catalog profile's game-revision evidence.
/// `NotBaselined` means readable selected bytes have no saved identity baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceHealth {
    Unregistered,
    Current,
    Missing,
    Unreadable,
    Changed,
    NotChecked,
    NotBaselined,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SourceRemovalPreview {
    pub source: SourceRecord,
    pub preview_sha256: String,
    pub dependent_port_ids: Vec<String>,
    pub installed_dependent_port_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ArtifactIdentity {
    pub asset_name: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BundledRuntime {
    pub asset: ReleaseAsset,
    pub archive_root: String,
    pub target_directory: String,
    pub executable: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeOrigin {
    VerifiedDownload,
    AdoptedTree,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuntimeIdentity {
    pub origin: RuntimeOrigin,
    pub artifact: ArtifactIdentity,
    pub archive_root: String,
    pub target_directory: String,
    pub executable: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct InstallRecord {
    pub id: String,
    pub port_id: String,
    pub version: String,
    pub path: PathBuf,
    pub channel: ReleaseChannel,
    pub installed_at: i64,
    pub verified: bool,
    pub staged: bool,
    #[serde(default)]
    pub artifact: ArtifactIdentity,
    #[serde(default)]
    pub runtime: Option<RuntimeIdentity>,
    #[serde(default)]
    pub manifest_sha256: String,
    #[serde(default)]
    pub selected_executable: PathBuf,
}

/// The exact download reviewed during a user-selected setup or replacement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SetupDownloadSelection {
    pub release_id: crate::CatalogDownloadReleaseId,
    pub asset_id: crate::CatalogDownloadAssetId,
    pub release_tag: String,
    pub filename: String,
    /// SHA-256 of the observed download, without any claim about the launched program.
    pub download_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExternalRuntimeRecord {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_selected: Option<UserSelectedLaunch>,
    /// Last setup download bound to this registration's reviewed local choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_download: Option<SetupDownloadSelection>,
    pub id: String,
    pub port_id: String,
    pub path: PathBuf,
    pub executable: PathBuf,
    pub version: String,
    pub platform: Platform,
    pub archive_sha256: String,
    pub immutable_tree_sha256: String,
    pub registered_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retained_definition: Option<crate::DefinitionSelectionIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_preferences: Option<AcceptedSharedPreferencesBinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PortStatus {
    /// An interrupted cleanup of superseded versions that must finish first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_reclamation: Option<crate::PendingReclamation>,
    /// Recorded file preservation during the switch to the current active version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carried_files: Option<crate::CarriedFilesStatus>,
    /// Owned archive acquisition, separate from a staged or active runtime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acquisition: Option<GameUpdateAcquisition>,
    pub port_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_data_root: Option<PathBuf>,
    pub channel: ReleaseChannel,
    /// User-selected exact release, when this port does not follow its channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact_release: Option<crate::ExactReleaseSelection>,
    /// A saved pin Core cannot use. Checks and installs for this port stay held
    /// until the player follows the channel again; other ports are unaffected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact_release_hold: Option<crate::ExactReleaseHold>,
    pub update_policy: UpdatePolicy,
    pub active: Option<InstallRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_runtime: Option<ExternalRuntimeRecord>,
    pub previous: Option<InstallRecord>,
    pub staged: Option<InstallRecord>,
    #[serde(default)]
    pub last_launched_at: Option<i64>,
    #[serde(default)]
    pub successful_launches: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub readiness: Option<LaunchReadiness>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_update_check: Option<UpdateSnapshot>,
    /// For an externally owned runtime only: a newer upstream release than the
    /// one it was set up from or registered after, from the signed shared
    /// observation. Informational; Portcove never replaces that runtime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_upstream_release: Option<crate::ExternalUpstreamRelease>,
    /// Successor-definition policy decisions. Legacy catalog ports retain an empty list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub definition_operations: Vec<crate::DefinitionOperationAssessment>,
    /// Client-facing projection of core-owned operation guards. Execution rechecks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub port_actions: Vec<crate::PortActionAssessment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActivityTargetKind {
    Port,
    Source,
    Library,
}

impl std::fmt::Display for ActivityTargetKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Port => "port",
            Self::Source => "source",
            Self::Library => "library",
        })
    }
}

impl FromStr for ActivityTargetKind {
    type Err = PortcoveError;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "port" => Ok(Self::Port),
            "source" => Ok(Self::Source),
            "library" => Ok(Self::Library),
            _ => Err(PortcoveError::state(format!(
                "unknown activity target kind: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActivityOperation {
    SettingsChange,
    DownloadPackage,
    Prepare,
    UpdateCatalog,
    DiscoverSources,
    ImportSource,
    ImportLibrary,
    MoveLibrary,
    RelocateOutput,
    Launch,
    CheckUpdate,
    Backup,
    Restore,
    DeleteBackup,
    Install,
    Update,
    Reconcile,
    VerifyInstall,
    Activate,
    Rollback,
    Adopt,
    Remove,
    RemoveSource,
    RegisterExternal,
    RelinkExternal,
    RemoveExternal,
    RegisterSource,
    VerifySource,
}

impl std::fmt::Display for ActivityOperation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::SettingsChange => "settings_change",
            Self::DownloadPackage => "download_package",
            Self::Prepare => "prepare",
            Self::UpdateCatalog => "update_catalog",
            Self::ImportLibrary => "import_library",
            Self::DiscoverSources => "discover_sources",
            Self::ImportSource => "import_source",
            Self::MoveLibrary => "move_library",
            Self::RelocateOutput => "relocate_output",
            Self::Launch => "launch",
            Self::CheckUpdate => "check_update",
            Self::Backup => "backup",
            Self::Restore => "restore",
            Self::DeleteBackup => "delete_backup",
            Self::Install => "install",
            Self::Update => "update",
            Self::Reconcile => "reconcile",
            Self::VerifyInstall => "verify_install",
            Self::Activate => "activate",
            Self::Rollback => "rollback",
            Self::Adopt => "adopt",
            Self::Remove => "remove",
            Self::RemoveSource => "remove_source",
            Self::RegisterExternal => "register_external",
            Self::RelinkExternal => "relink_external",
            Self::RemoveExternal => "remove_external",
            Self::RegisterSource => "register_source",
            Self::VerifySource => "verify_source",
        })
    }
}

impl FromStr for ActivityOperation {
    type Err = PortcoveError;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "settings_change" => Ok(Self::SettingsChange),
            "download_package" => Ok(Self::DownloadPackage),
            "prepare" => Ok(Self::Prepare),
            "update_catalog" => Ok(Self::UpdateCatalog),
            "import_library" => Ok(Self::ImportLibrary),
            "discover_sources" => Ok(Self::DiscoverSources),
            "import_source" => Ok(Self::ImportSource),
            "move_library" => Ok(Self::MoveLibrary),
            "relocate_output" => Ok(Self::RelocateOutput),
            "launch" => Ok(Self::Launch),
            "check_update" => Ok(Self::CheckUpdate),
            "backup" => Ok(Self::Backup),
            "restore" => Ok(Self::Restore),
            "delete_backup" => Ok(Self::DeleteBackup),
            "install" => Ok(Self::Install),
            "update" => Ok(Self::Update),
            "reconcile" => Ok(Self::Reconcile),
            "verify_install" => Ok(Self::VerifyInstall),
            "activate" => Ok(Self::Activate),
            "rollback" => Ok(Self::Rollback),
            "adopt" => Ok(Self::Adopt),
            "remove" => Ok(Self::Remove),
            "remove_source" => Ok(Self::RemoveSource),
            "register_external" => Ok(Self::RegisterExternal),
            "relink_external" => Ok(Self::RelinkExternal),
            "remove_external" => Ok(Self::RemoveExternal),
            "register_source" => Ok(Self::RegisterSource),
            "verify_source" => Ok(Self::VerifySource),
            _ => Err(PortcoveError::state(format!(
                "unknown activity operation: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LaunchSessionPhase {
    Preparing,
    Spawning,
    Running,
    Collecting,
    Recovering,
}

impl std::fmt::Display for LaunchSessionPhase {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Preparing => "preparing",
            Self::Spawning => "spawning",
            Self::Running => "running",
            Self::Collecting => "collecting",
            Self::Recovering => "recovering",
        })
    }
}

impl FromStr for LaunchSessionPhase {
    type Err = PortcoveError;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "preparing" => Ok(Self::Preparing),
            "spawning" => Ok(Self::Spawning),
            "running" => Ok(Self::Running),
            "collecting" => Ok(Self::Collecting),
            "recovering" => Ok(Self::Recovering),
            _ => Err(PortcoveError::state(format!(
                "unknown launch session phase: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LaunchSessionRecord {
    pub id: String,
    pub port_id: String,
    pub install_id: String,
    pub install_root: PathBuf,
    #[serde(default)]
    pub owner_kind: LaunchOwnerKind,
    pub supervisor_pid: u32,
    pub supervisor_identity: Option<String>,
    pub child_pid: Option<u32>,
    pub child_identity: Option<String>,
    pub phase: LaunchSessionPhase,
    pub outcome: Option<LaunchSessionOutcome>,
    pub exit_code: Option<i32>,
    pub message: Option<String>,
    pub started_at: i64,
    pub updated_at: i64,
    pub finished_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LaunchOwnerKind {
    #[default]
    Managed,
    External,
}

impl std::fmt::Display for LaunchOwnerKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Managed => "managed",
            Self::External => "external",
        })
    }
}

impl FromStr for LaunchOwnerKind {
    type Err = PortcoveError;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "managed" => Ok(Self::Managed),
            "external" => Ok(Self::External),
            _ => Err(PortcoveError::state(format!(
                "unknown launch owner kind: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LaunchSessionOutcome {
    Succeeded,
    Failed,
    Cancelled,
}

impl std::fmt::Display for LaunchSessionOutcome {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        })
    }
}

impl FromStr for LaunchSessionOutcome {
    type Err = PortcoveError;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(PortcoveError::state(format!(
                "unknown launch session outcome: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchStdio {
    Inherit,
    Null,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchSignal {
    Interrupt,
    Terminate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupervisedLaunchOutcome {
    pub session_id: String,
    pub child_pid: u32,
    pub exit_code: Option<i32>,
    pub successful: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActivityStatus {
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl std::fmt::Display for ActivityStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        })
    }
}

impl FromStr for ActivityStatus {
    type Err = PortcoveError;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "running" => Ok(Self::Running),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(PortcoveError::state(format!(
                "unknown activity status: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActivityLiveness {
    Active,
    Interrupted,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActivityRecord {
    pub id: String,
    /// Best-effort ownership observation, not a replacement for terminal results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub liveness: Option<ActivityLiveness>,
    pub operation: ActivityOperation,
    pub target_kind: ActivityTargetKind,
    pub target_id: Option<String>,
    pub status: ActivityStatus,
    pub message: Option<String>,
    #[serde(default)]
    pub failure: Option<crate::FailureReport>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub cancellation: Option<crate::CancellationState>,
}

/// A complete view of current and actionable work plus a bounded terminal window.
///
/// `records` is deterministically ordered and contains each durable activity at
/// most once even when it belongs to several protected sets. The three ID lists
/// are complete for the same SQLite snapshot. Failed attention remains complete
/// within the durable 1,000-terminal-record retention policy; older terminal
/// records are retired. Only the ordinary terminal-history presentation is
/// windowed further.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActivityFeed {
    pub records: Vec<ActivityRecord>,
    pub current_activity_ids: Vec<String>,
    pub attention_required_activity_ids: Vec<String>,
    pub recovery_required_activity_ids: Vec<String>,
    pub active_and_actionable_complete: bool,
    pub terminal_history_limit: usize,
    pub terminal_history_count: usize,
    pub terminal_history_complete: bool,
}

/// Essential read model used to hydrate one interactive workspace.
///
/// Diagnostics are intentionally excluded because they may perform slower host
/// probes and must not delay catalog, library, source, or activity rendering.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceSnapshot {
    pub catalog: CatalogDocument,
    pub statuses: Vec<PortStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listing_catalog: Option<CatalogListingDocument>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listing_statuses: Vec<PortListingStatus>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_setups: Vec<crate::PendingSetupRecord>,
    pub sources: Vec<SourceRecord>,
    pub activities: ActivityFeed,
    /// Additive ephemeral read model. Older hosts may omit it; clients must not
    /// infer coherent installed contexts from port-level declarations instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browsing: Option<crate::CatalogBrowsingSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StorageSummary {
    pub library_root: PathBuf,
    pub volume_total_bytes: u64,
    pub volume_available_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HostToolState {
    Available,
    Missing,
    Misconfigured,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HostToolSource {
    Environment,
    Saved,
    Discovery,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HostToolStatus {
    pub id: String,
    pub display_name: String,
    pub state: HostToolState,
    pub path: Option<PathBuf>,
    pub source: Option<HostToolSource>,
    pub configuration_variable: String,
    pub purpose: String,
    pub official_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DoctorReport {
    pub platform: Platform,
    pub library: StorageSummary,
    pub catalog_port_count: usize,
    pub catalog_provenance: crate::CatalogProvenance,
    pub installed_port_count: usize,
    pub registered_source_count: usize,
    pub host_tools: Vec<HostToolStatus>,
    pub repair: RepairPlan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RepairItemKind {
    MalformedJournal,
    RetainedPreparation,
    PartialOperation,
    CleanupPending,
    OrphanedFinalDirectory,
    MissingRegisteredPath,
    DegradedBackup,
    BackupRecoveryRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RepairItem {
    pub kind: RepairItemKind,
    pub operation_id: Option<String>,
    pub port_id: Option<String>,
    pub path: Option<PathBuf>,
    pub message: String,
    pub proposed_action: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RepairPlan {
    pub generated_at: i64,
    pub items: Vec<RepairItem>,
    /// Absent in older reports. A successful current enumeration can still
    /// contain invalid rows and is never proof that operations may be recovered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub journal_diagnostics: Option<JournalDiagnostics>,
}

/// Complete SQL enumeration is distinct from successful row interpretation.
/// This is observation only; even a decoded row is not proof of recoverability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JournalDiagnostics {
    pub enumeration_complete: bool,
    pub enumerated_rows: usize,
    pub decoded_rows: usize,
    /// False when malformed state prevents dependent orphan/backup assessments.
    pub related_assessments_complete: bool,
    pub problems: Vec<JournalRowProblem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JournalRowProblem {
    /// Local SQLite locator, never an operation capability or filesystem path.
    pub rowid: i64,
    /// Bounded untrusted observations. Absent if unreadable or unsafe to display.
    pub operation_id: Option<String>,
    pub operation_kind: Option<String>,
    pub port_id: Option<String>,
    pub stage: JournalValidationStage,
    /// Static explanation; never raw JSON, parser text, paths or environment data.
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JournalValidationStage {
    Columns,
    Kind,
    Phase,
    Payload,
    Family,
    Acquisition,
    AcquisitionInventory,
}

/// The version change an automatic snapshot protects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VersionChangeKind {
    Update,
    Activation,
    Rollback,
}

/// Marks a snapshot Portcove took itself before a version change. Manual
/// snapshots carry none, and retention never removes a snapshot without one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AutomaticSnapshotLabel {
    pub operation: VersionChangeKind,
    pub from_version: Option<String>,
    pub to_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum BackupRecoveryReview {
    #[serde(rename = "legacy_install_and_data_v1")]
    LegacyInstallAndDataV1,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BackupRecord {
    /// Inventory-only discovery. Planning verifies the retained snapshot and installations again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_review: Option<BackupRecoveryReview>,
    /// Present only for snapshots Portcove took automatically.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic: Option<AutomaticSnapshotLabel>,
    pub id: String,
    pub port_id: String,
    pub path: PathBuf,
    pub created_at: i64,
    pub file_count: u64,
    pub size: u64,
    pub sha256: String,
    /// Unknown player-side files kept in the backup's separate area (#5359).
    /// They are not counted in `file_count`, and restore does not put them
    /// back. Omitted when zero.
    #[serde(default, skip_serializing_if = "is_zero_count")]
    pub unknown_file_count: u64,
}

pub(crate) fn is_zero_count(value: &u64) -> bool {
    *value == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BackupProblemKind {
    MissingManifest,
    UnreadableManifest,
    MalformedManifest,
    IdentityMismatch,
    UnsupportedEntry,
    RecoveryRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BackupProblem {
    pub kind: BackupProblemKind,
    pub backup_id: Option<String>,
    pub operation_id: Option<String>,
    pub path: PathBuf,
    pub message: String,
    pub proposed_action: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BackupInventoryState {
    Healthy,
    Degraded,
    RecoveryRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BackupInventory {
    pub port_id: String,
    /// Read-only coverage interpretation; absent in older API responses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protection: Option<crate::service::PlayerDataProtection>,
    /// Read-only eligibility to attempt creation; execution rechecks under its lock.
    pub create_assessment: crate::PortActionAssessment,
    /// Eligibility to review a usable snapshot; consent and execution remain authoritative.
    pub restore_assessment: crate::PortActionAssessment,
    pub state: BackupInventoryState,
    pub backups: Vec<BackupRecord>,
    pub problems: Vec<BackupProblem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RestoreResult {
    pub restored_backup: BackupRecord,
    pub safety_backup: Option<BackupRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InstallPlanAction {
    AlreadyActive,
    UseStaged,
    ReuseRetained,
    BlockedUnverified,
    Download,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceRequirementRole {
    GameSource,
    Bios,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InstallSourceRequirement {
    pub profile_id: String,
    pub label: String,
    pub role: SourceRequirementRole,
    pub registered: bool,
    /// The definition offers this source but does not require it; an unregistered
    /// optional source never blocks installing, updating or launching.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
}

/// The one rule for whether a source holds installing and updating: an unregistered
/// required source does; an optional one never does.
pub(crate) fn source_blocks_setup(registered: bool, optional: bool) -> bool {
    !registered && !optional
}

impl InstallSourceRequirement {
    /// See [`source_blocks_setup`].
    pub(crate) fn blocks_setup(&self) -> bool {
        source_blocks_setup(self.registered, self.optional)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct InstallPlan {
    pub port_id: String,
    pub channel: ReleaseChannel,
    pub platform: Platform,
    pub release: ResolvedRelease,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact_release: Option<crate::ExactReleaseSelection>,
    pub bundled_runtime: Option<BundledRuntime>,
    pub download_bytes: u64,
    /// Required recipe inputs in addition to the primary release and bundled runtime.
    /// These are cold acquisition quantities; existing cache reuse is not guaranteed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auxiliary_downloads: Vec<ReleaseAsset>,
    /// Execution's temporary free-space floor, not a final installed-size estimate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporary_space: Option<InstallSpaceRequirement>,
    pub action: InstallPlanAction,
    pub source_requirements: Vec<InstallSourceRequirement>,
    pub storage: StorageSummary,
    pub output_location: PortOutputLocation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preservation_notices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_preferences: Option<ManagedSharedPreferencesReview>,
    /// Microsoft runtimes the program of the verified package this plan would
    /// activate most likely needs, and whether this Windows host has them. Read
    /// before activation only when that package is already on this computer (a
    /// staged or retained copy). Absent when it was not assessed: a download
    /// plan, a non-Windows host or a program that is not a Windows program.
    /// Informational: outside review digests, and it never blocks or changes
    /// installation or activation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_prerequisites: Option<crate::RuntimePrerequisiteReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct InstallSpaceRequirement {
    pub path: PathBuf,
    pub required_bytes: u64,
    pub available_bytes: Option<u64>,
    pub volume_identity: Option<String>,
    /// Unknown when capacity could not be observed. Execution always rechecks.
    pub sufficient: Option<bool>,
}

/// Exact registered-input review for the first managed installation.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GameInstallPlan {
    pub plan: InstallPlan,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_choice: Option<String>,
    /// The exact existing copy that execution will activate, if any.
    pub selected_install: Option<InstallRecord>,
    pub plan_sha256: String,
}

/// Durable acquisition state. No phase grants permission to prepare or activate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GameUpdateAcquisitionPhase {
    Acquiring,
    Verifying,
    Acquired,
    AttentionRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GameUpdateAcquisition {
    pub id: String,
    pub port_id: String,
    pub platform: Platform,
    pub release: ResolvedRelease,
    pub phase: GameUpdateAcquisitionPhase,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A reviewed game update, independent of the saved automatic-update policy.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GameUpdatePlan {
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) explicit_package_proof_sha256: Option<String>,
    /// Exact retained archive selected by this review; never authorization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acquisition: Option<GameUpdateAcquisition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_transition: Option<ArchiveDataTransitionReview>,
    pub plan: InstallPlan,
    /// Read-only decision for this exact reviewed candidate, not authorization.
    pub assessment: crate::PortActionAssessment,
    pub activate: bool,
    pub plan_sha256: String,
    /// Archive-only review for the same candidate. Acquisition still revalidates it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_only_plan_sha256: Option<String>,
    /// Informational upstream notes for this review. Read from cached provider
    /// metadata only, excluded from `plan_sha256`, never authority. Absent when
    /// the provider has no hosted release page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_notes: Option<UpdateReleaseNotes>,
}

/// Upstream releases between the installed version (exclusive) and the offered
/// version (inclusive), newest first. Notes are untrusted plain text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UpdateReleaseNotes {
    /// The project's release list page. Present only when Desktop may open it: it is
    /// built by Portcove and passes the same reviewed-link check as other handoffs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub releases_url: Option<String>,
    /// Empty when the notes are unknown: not cached, or the offered release is not listed.
    pub entries: Vec<UpdateReleaseNotesEntry>,
    pub coverage: UpdateReleaseNotesCoverage,
}

/// How far `UpdateReleaseNotes::entries` reaches toward the installed version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UpdateReleaseNotesCoverage {
    /// Every eligible release since the installed version is listed.
    Complete,
    /// Only the newest releases are listed; older ones since the installed version exist.
    Shortened,
    /// The installed version was not found in the usable cached release list.
    InstalledNotListed,
    /// The installed version is newer than the offered one; only the offered release is listed.
    InstalledNewer,
    /// A rolling release is republished in place; only its current notes are listed.
    RollingRelease,
    /// No notes are known for the offered release.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UpdateReleaseNotesEntry {
    /// The release tag, normalized for display.
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Provider timestamp in RFC 3339 shape; absent when missing or malformed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
    /// Normalized plain text; may contain unrendered Markdown or HTML source.
    pub notes: String,
    pub notes_truncated: bool,
    /// This release's page. Present only when Desktop may open it: it is built by
    /// Portcove under the port's own release repository from a plain tag and passes
    /// the reviewed-link check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ArchiveDataTransitionReview {
    pub preimage_sha256: String,
    pub producing_archive_sha256: String,
    pub retained_installations: u32,
    pub temporary_space: InstallSpaceRequirement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OutputLocationSource {
    RequestOverride,
    PortSetting,
    LibraryDefault,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PortOutputLocation {
    pub port_id: String,
    pub library_root: PathBuf,
    pub default_output_directory: PathBuf,
    pub configured_output_directory: Option<PathBuf>,
    pub effective_output_directory: PathBuf,
    pub selection_source: OutputLocationSource,
    pub user_data_root: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OutputDestinationAvailability {
    Available,
    Full,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OutputDestinationOwnership {
    LibraryDefault,
    Unclaimed,
    OwnedByPort,
    OwnedByAnotherPort,
    UnrelatedContent,
    Invalid,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OutputAffectedInstall {
    pub install_id: String,
    pub version: String,
    pub path: PathBuf,
    pub active: bool,
    pub previous: bool,
    pub staged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OutputDestinationPreview {
    pub port_id: String,
    pub current: PortOutputLocation,
    pub proposed: PortOutputLocation,
    pub reset_to_default: bool,
    pub availability: OutputDestinationAvailability,
    pub ownership: OutputDestinationOwnership,
    pub available_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub volume_identity: Option<String>,
    pub validation_errors: Vec<String>,
    pub affected_installs: Vec<OutputAffectedInstall>,
    pub moves_existing_install: bool,
    pub preview_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PortPaths {
    pub port_id: String,
    pub library_root: PathBuf,
    pub user_data_root: PathBuf,
    pub active_install_root: Option<PathBuf>,
    pub previous_install_root: Option<PathBuf>,
    pub staged_install_root: Option<PathBuf>,
    pub output_location: PortOutputLocation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SetupExplanation {
    pub definition_sha256: String,
    pub retained: bool,
    pub platforms: Vec<Platform>,
    pub installation_method: Option<InstallationMethod>,
    pub source_requirements: Vec<SourceRequirementPresentation>,
    pub saves_and_settings: Option<SavesAndSettingsBehavior>,
    pub persistent_paths: Vec<String>,
    pub persistent_file_patterns: Vec<PersistentFilePattern>,
    pub manual_preparation: Option<String>,
    pub manual_setup: Option<ManualSetupGuide>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LaunchReadiness {
    /// Mechanical explanation from the effective (possibly retained) contract.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_contract: Option<SetupExplanation>,
    pub launchable: bool,
    pub blockers: Vec<LaunchBlocker>,
    pub pending_setup: bool,
    /// Core-owned managed preparation route for the retained active installation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preparation_mode: Option<crate::PreparationMode>,
    /// Original file representation required by the effective runtime contract.
    /// This is independent of source identity health and uses the retained
    /// definition when an external runtime is registered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_source_extension: Option<String>,
    /// The effective active installation can use the default game-source registration
    /// for edition artwork after fresh byte verification. Omitted when launch can
    /// use different bytes or Core cannot establish the default's eligibility.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_game_source_profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceHealth>,
    /// The saved game-file folder holding this game's missing or unreadable
    /// original, when that folder is currently unavailable: reconnecting it is
    /// the fix, and nothing was deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_folder_unavailable: Option<std::path::PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bios: Option<SourceHealth>,
    /// Descriptive input evidence for this retained installed release. Missing
    /// legacy fields and unreviewed contracts never establish compatibility.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_assessment: Option<crate::SourceAssessment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bios_assessment: Option<crate::SourceAssessment>,
    /// Discs a player may choose at launch, from the effective contract of a
    /// Portcove-managed multi-disc installation. Absent for every other route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selectable_discs: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LaunchBlocker {
    MissingSource,
    UnreadableSource,
    ChangedSource,
    IncompatibleSource,
    MissingBios,
    UnreadableBios,
    ChangedBios,
    IncompatibleBios,
    MissingRuntime,
    PreparationRequired,
    SharedPreferencesReviewRequired,
    SharedPreferencesUnavailable,
    InvalidInstallation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResolvedRelease {
    pub version: String,
    pub channel: ReleaseChannel,
    pub published_at: Option<String>,
    pub asset: ReleaseAsset,
    // Why a GitHub release resolution followed this asset's uploader, recorded
    // with the build so activation, rollback and recovery can apply the same
    // decision later. Absent for every other provider and for curated releases.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploader_continuity: Option<UploaderContinuityRecord>,
}

// Why uploader continuity allowed a GitHub asset, as observed when it was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum UploaderContinuityBasis {
    // Uploaded before the 2026-11-14 baseline.
    PredatesBaseline,
    RepositoryOwner,
    ProjectAutomation,
    // The uploader also published this project before the baseline.
    Established,
    // A maintainer reviewed and accepted this uploader for the integration.
    Accepted,
    // The provider response carried no uploader facts (UNKNOWN).
    NotObserved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UploaderContinuityRecord {
    pub basis: UploaderContinuityBasis,
    // GitHub account ID of the uploader, when one was observed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploader_id: Option<u64>,
    // The asset's provider `created_at`, when observed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploaded_at: Option<String>,
}

/// What one check of one game is expected to ask of its release provider, computed
/// locally from the persisted conditional-request cache without any network call.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RequestCostForecast {
    /// Requests expected to count against the provider's primary rate limit under
    /// the current sign-in. Anonymous GitHub reads count even when a cached
    /// validator lets GitHub answer `304`; only an authenticated `304` is exempt,
    /// so a signed-in estimate assumes cached resources are unchanged. A saved
    /// GitHub package choice budgets a typical fresh inventory (three asset pages
    /// per release); larger releases, changed resources and cached conditional
    /// responses can make the actual cost higher or lower. The forecast is advisory.
    pub counted_requests: u32,
    /// The part of `counted_requests` that signing in would move to a higher limit:
    /// anonymous ordinary reads, and none once signed in. A managed-definition port
    /// deliberately sends no credential, so it never counts here.
    pub sign_in_relief_requests: u32,
}

/// An update check that did not run because a provider allowance or throttle
/// stopped it (a refusal, a deferral within the same bulk check, or a rate-limited
/// answer). The game's update state is unknown, never "checked" or "up to date";
/// the next bulk check after `resets_at` starts with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UpdateCheckDeferral {
    /// When the allowance is expected to reopen, in Unix seconds, if known.
    pub resets_at: Option<i64>,
    /// True when the provider reported `resets_at`; false when Portcove estimated it.
    pub reset_reported: bool,
}

/// The expected provider cost of checking a set of games at once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UpdateCheckForecast {
    pub games: u32,
    pub counted_requests: u32,
    pub sign_in_relief_requests: u32,
}

impl UpdateCheckForecast {
    /// Whether the anonymous allowance still available cannot cover this check, and
    /// signing in would actually relieve some of it.
    pub fn sign_in_would_help(&self, remaining_anonymous_requests: u64) -> bool {
        self.sign_in_relief_requests > 0
            && u64::from(self.counted_requests) > remaining_anonymous_requests
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct UpdateCheck {
    pub port_id: String,
    pub channel: ReleaseChannel,
    pub installed_version: Option<String>,
    #[serde(default)]
    pub installed_artifact: Option<ArtifactIdentity>,
    #[serde(default)]
    pub installed_runtime: Option<RuntimeIdentity>,
    #[serde(default)]
    pub required_runtime: Option<RuntimeIdentity>,
    pub update_available: bool,
    pub release: ResolvedRelease,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact_release: Option<crate::ExactReleaseSelection>,
    /// The channel's ordinary candidate when it differs from the exact target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_latest_version: Option<String>,
    /// Repository maintenance facts from the provider's most recent observation of
    /// this port. Absent means unknown, never active. It may be older than
    /// `checked_at` when this check did not read the repository itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_activity: Option<UpstreamActivity>,
}

/// What the release provider reported about the upstream repository while Portcove
/// was already reading it to select a release. A maintenance observation only: it
/// grants or revokes no release, update, install or catalog authority, and it is
/// not the catalog's reviewed `upstream_status` declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UpstreamActivity {
    /// The GitHub `owner/name` repository these facts describe. A port whose
    /// catalog provider or repository differs no longer owns this observation.
    /// Empty (an observation without a recorded repository) describes no port.
    #[serde(default)]
    pub repository: String,
    /// Unix seconds when the provider reported these facts.
    pub observed_at: i64,
    /// The repository owner archived the repository (read-only upstream).
    pub archived: bool,
    /// Unix seconds of the latest push the provider reported, when it reported one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_change_at: Option<i64>,
}

impl UpstreamActivity {
    /// Whether the port's current catalog definition still names this repository.
    /// GitHub owner and repository names are case-insensitive.
    pub fn describes(&self, port: &PortDefinition) -> bool {
        port.release.provider == ReleaseSource::Github
            && !self.repository.is_empty()
            && port
                .release
                .repository
                .eq_ignore_ascii_case(&self.repository)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct UpdateSnapshot {
    pub checked_at: i64,
    pub check: UpdateCheck,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReconcileAction {
    UpToDate,
    Notify,
    Staged,
    Activated,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReconcileResult {
    pub port_id: String,
    pub policy: UpdatePolicy,
    pub action: ReconcileAction,
    pub check: UpdateCheck,
    pub install: Option<InstallRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OperationTarget {
    pub kind: ActivityTargetKind,
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OperationResult {
    Succeeded,
    Failed,
    Cancelled,
}

impl OperationResult {
    pub fn from_result<T>(result: &crate::Result<T>) -> Self {
        match result {
            Ok(_) => Self::Succeeded,
            Err(error) if error.code == crate::ErrorCode::Cancelled => Self::Cancelled,
            Err(_) => Self::Failed,
        }
    }
}

/// Versioned best-effort progress envelope. Durable activity history remains
/// authoritative after reconnect or restart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OperationEvent {
    pub schema_version: u32,
    pub operation_id: String,
    pub parent_operation_id: Option<String>,
    pub sequence: u64,
    pub timestamp_ms: i64,
    pub operation: String,
    pub target: Option<OperationTarget>,
    #[serde(flatten)]
    pub event: OperationEventKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProgressUnit {
    Bytes,
    Items,
    Ports,
    Indeterminate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OperationEventKind {
    Started,
    /// Best-effort, exact source discovery evidence. Registration still requires
    /// a fresh import plan and explicit acceptance.
    SourceCandidate {
        profile_id: String,
        path: PathBuf,
        sha256: String,
        size: u64,
    },
    Progress {
        phase: String,
        /// Stable producer identity, independent of translated display wording.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        phase_id: Option<String>,
        /// Absent on older producers; clients must not infer it from phase text.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<ProgressUnit>,
        completed: u64,
        total: Option<u64>,
    },
    Message {
        level: String,
        message: String,
    },
    Finished {
        result: OperationResult,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CapabilityDocument {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listing_formats: Vec<u32>,
    /// Independently negotiated signed-directory transport representations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listing_delivery_carriers: Vec<String>,
    /// Named definition-delivery features, such as `catalog.policy-decision-v2`.
    /// A publisher emits a newer form only after a released reader lists it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub definition_features: Vec<String>,
    /// Reader limits for signed descriptive delivery. Absent on older readers,
    /// which enforce the released bounds documented in `SIGNED-CATALOG.md`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listing_delivery_limits: Option<ListingDeliveryLimits>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port_capability_schema: Option<u32>,
    pub schema_version: u32,
    /// Optional read-only destination handoff; negotiate independently of API/events.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork_handoff_schema: Option<u32>,
    /// Schema used by JSONL operation events, independently from result envelopes.
    pub operation_event_schema_version: u32,
    pub product: String,
    pub product_version: String,
    pub commands: Vec<String>,
    pub platforms: Vec<Platform>,
    pub adapters: Vec<AdapterKind>,
    /// Installed engine contracts; these do not grant definition admission.
    pub engine_templates: Vec<crate::EngineTemplateCapability>,
    pub machine_formats: Vec<String>,
    pub raw_stream_commands: Vec<String>,
    pub failure_isolated_batches: Vec<String>,
    pub port_operation_locking: String,
}

/// Limits a client applies to signed descriptive delivery. Instead of the
/// released 10,000-entry count, each listing and withdrawal is charged against
/// one measured working-memory element budget per admission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListingDeliveryLimits {
    /// Largest authenticated listing target body, either carrier.
    pub target_bytes: u64,
    /// Largest decoded compact directory admitted and retained.
    pub decoded_bytes: u64,
    /// Largest single compact listing record.
    pub record_bytes: u64,
    /// Largest signed definition index.
    pub definition_index_bytes: u64,
    /// Working-memory element budget of one directory admission.
    pub element_budget_bytes: u64,
    /// Charge per listing against the element budget.
    pub listing_charge_bytes: u64,
    /// Charge per withdrawal against the element budget.
    pub withdrawal_charge_bytes: u64,
}

impl ListingDeliveryLimits {
    pub fn current() -> Self {
        use crate::definition_repository::publisher_policy::listing_delivery;
        Self {
            target_bytes: listing_delivery::MAX_BYTES as u64,
            decoded_bytes: listing_delivery::MAX_COMPACT_DECODED_BYTES as u64,
            record_bytes: portcove_listing_carrier::MAX_COMPACT_RECORD_BYTES as u64,
            definition_index_bytes: crate::definition_index::MAX_INDEX_BYTES as u64,
            element_budget_bytes: listing_delivery::ELEMENT_WORKING_BUDGET as u64,
            listing_charge_bytes: listing_delivery::LISTING_WORKING_BYTES as u64,
            withdrawal_charge_bytes: listing_delivery::WITHDRAWAL_WORKING_BYTES as u64,
        }
    }
}

impl CapabilityDocument {
    pub fn current() -> Self {
        Self {
            schema_version: crate::API_SCHEMA_VERSION,
            listing_formats: (5..=crate::catalog::listings::MAX_LISTING_FORMAT).collect(),
            listing_delivery_carriers: vec![
                "json-v1".into(),
                crate::definition_repository::publisher_policy::listing_delivery::COMPACT_CARRIER
                    .into(),
                crate::definition_repository::publisher_policy::listing_delivery::manifest::MANIFEST_CARRIER
                    .into(),
            ],
            definition_features: crate::definition_capabilities::supported_definition_features(),
            listing_delivery_limits: Some(ListingDeliveryLimits::current()),
            port_capability_schema: Some(1),
            artwork_handoff_schema: Some(crate::ARTWORK_HANDOFF_SCHEMA),
            operation_event_schema_version: crate::OPERATION_EVENT_SCHEMA_VERSION,
            product: "Portcove".into(),
            product_version: env!("CARGO_PKG_VERSION").into(),
            commands: vec![
                "port-capabilities".into(),
                "auth".into(),
                "backup".into(),
                "backup.ghostship-legacy-plan".into(),
                "backup.ghostship-legacy-recover".into(),
                "saves".into(),
                "saves.export-preview".into(),
                "saves.export".into(),
                "saves.import-preview".into(),
                "saves.import".into(),
                "saves.folder-status".into(),
                "saves.folder-push".into(),
                "saves.folder-pull-preview".into(),
                "saves.folder-pull".into(),
                "saves.folder-set-aside".into(),
                "game-settings".into(),
                "game-settings.list".into(),
                "game-settings.review".into(),
                "game-settings.apply".into(),
                "artwork".into(),
                "artwork.handoff".into(),
                "artwork.handoff-bytes".into(),
                "artwork.steamgriddb".into(),
                "artwork.steamgriddb.status".into(),
                "artwork.steamgriddb.set-key".into(),
                "artwork.steamgriddb.clear-key".into(),
                "artwork.steamgriddb.search".into(),
                "artwork.steamgriddb.candidates".into(),
                "artwork.steamgriddb.choose".into(),
                "artwork.steamgriddb.check-listings".into(),
                "catalog".into(),
                "catalog.listings".into(),
                "catalog.listing-refresh".into(),
                "catalog.listing-status".into(),
                "catalog.inspect-listings".into(),
                "catalog.check-capabilities".into(),
                "catalog.definition-authority".into(),
                "catalog.definition-refresh".into(),
                "external".into(),
                "external.review".into(),
                "external.relink".into(),
                "external.managed-preview".into(),
                "external.change-to-managed".into(),
                "external.select".into(),
                "external.select-relink".into(),
                "setup".into(),
                "setup.candidates".into(),
                "setup.preview".into(),
                "setup.download".into(),
                "setup.pending".into(),
                "setup.forget".into(),
                "source".into(),
                "source.reuse".into(),
                "source.roots".into(),
                "source.roots.scan".into(),
                "source.roots.matches".into(),
                "source.roots.profiles".into(),
                "source.roots.stores".into(),
                "source.query".into(),
                "tool".into(),
                "status".into(),
                "activity".into(),
                "cancel".into(),
                "storage".into(),
                "library".into(),
                "library.identity".into(),
                "doctor".into(),
                "about".into(),
                "plan".into(),
                "preparation".into(),
                "preparation.cleanup".into(),
                "paths".into(),
                "check".into(),
                "reconcile".into(),
                "install".into(),
                "installation.review".into(),
                "installation.runtimes".into(),
                "installation.retained".into(),
                "installation.reference".into(),
                "installation.reference-plan".into(),
                "installation.reference-bind".into(),
                "installation.reference-removal-plan".into(),
                "installation.reference-remove".into(),
                "adopt".into(),
                "launcher-library.inspect".into(),
                "launcher-library.adopt".into(),
                "games".into(),
                "games.list".into(),
                "games.add".into(),
                "games.remove".into(),
                "games.batch-plan".into(),
                "games.batch-run".into(),
                "games.batch-resume".into(),
                "games.batch-cancel".into(),
                "games.batch-show".into(),
                "games.intent".into(),
                "games.intents".into(),
                "games.notices".into(),
                "games.intents-acknowledge".into(),
                "games.setup-ready".into(),
                "games.folder-setup".into(),
                "games.folder-setup-choose".into(),
                "games.folder-setup-copy".into(),
                "games.folder-setups".into(),
                "ensure".into(),
                "update".into(),
                "verify".into(),
                "activate".into(),
                "rollback".into(),
                "remove".into(),
                "remove.preview".into(),
                "channel".into(),
                "policy".into(),
                "exec".into(),
                "launch".into(),
                "launch.show".into(),
                "launch.recover".into(),
                "capabilities".into(),
                "schema".into(),
            ],
            platforms: vec![
                Platform::WindowsX86_64,
                Platform::LinuxX86_64,
                Platform::MacosX86_64,
                Platform::MacosAarch64,
            ],
            adapters: AdapterKind::ALL.to_vec(),
            engine_templates: crate::EngineTemplateCapability::current(),
            machine_formats: vec!["json".into(), "jsonl".into()],
            raw_stream_commands: vec!["exec".into()],
            failure_isolated_batches: vec![
                "check".into(),
                "reconcile".into(),
                "update".into(),
                "source.verify".into(),
            ],
            port_operation_locking: "per_port_fail_fast".into(),
        }
    }
}
