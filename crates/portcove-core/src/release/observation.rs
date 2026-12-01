use std::{collections::HashSet, path::Path};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{GithubRelease, choose_asset, parse_digest, select_observation_channel_candidate};
use crate::route_facts::{
    ArtifactFact, AssetIdentity, Coverage, FactProvenance, ObservedReleaseFacts, RouteHold,
    assign_role, declared_runtime, runtime_hold, structured_claim, suggest_from_filename,
};
use crate::{
    API_SCHEMA_VERSION, AdapterKind, Platform, PortDefinition, PortcoveError, ReleaseAsset,
    ReleaseChannel, ReleaseSource, ResolvedRelease, Result, path::read_bounded_regular,
};

/// Version of this module's typed fact derivation.
const OBSERVATION_PARSER_VERSION: u32 = 1;

#[derive(Debug, Serialize, JsonSchema)]
pub struct UpstreamObservationReport {
    pub format: u32,
    pub engine_api_schema_version: u32,
    pub port_id: String,
    pub repository_id: u64,
    pub adapter: AdapterKind,
    pub facts_sha256: String,
    pub catalog_definition_sha256: String,
    pub observed_at: String,
    pub eligibility_scope: String,
    pub evidence: ObservationEvidence,
    pub projections: Vec<ChannelObservation>,
    /// Typed role and host facts for each release a projection observed
    /// (latest observed, channel candidate, reviewed fallback or eligible), in
    /// provider order. A consumer checks each fact's `source` before treating
    /// its role as authorized.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub release_facts: Vec<ObservedReleaseFacts>,
    pub fact_provenance: FactProvenance,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ObservationEvidence {
    pub provider_authenticated: bool,
    pub artifact_bytes_verified: bool,
    pub catalog_admission_assessed: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ObservedReleaseIdentity {
    pub id: u64,
    pub tag: String,
    pub published_at: Option<String>,
    pub provider_prerelease: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ObservedResolution {
    pub release_id: u64,
    pub asset_id: u64,
    pub release: ResolvedRelease,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ChannelObservation {
    pub platform: Platform,
    pub channel: ReleaseChannel,
    pub latest_observed: Option<ObservedReleaseIdentity>,
    pub channel_candidate: Option<ObservedReleaseIdentity>,
    pub latest_eligible: Option<ObservedResolution>,
    /// The reviewed release that replaces an excluded channel candidate. Its
    /// assets are needed to project it, like the candidate's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewed_fallback: Option<ObservedReleaseIdentity>,
    pub hold_reasons: Vec<String>,
    /// Typed holds beside the stable `hold_reasons` strings.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub route_holds: Vec<RouteHold>,
    /// The typed fact for the eligible or role-held artifact.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_artifact: Option<ArtifactFact>,
    /// Exact provider assets required for automatic integrity continuation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checksum_sources: Vec<ObservedChecksumSource>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ObservedChecksumSource {
    pub release_id: u64,
    pub asset_id: u64,
}

#[derive(Deserialize)]
struct ObservedRelease {
    id: u64,
    #[serde(flatten)]
    provider: GithubRelease,
}

fn json_digest(value: &Value) -> Result<String> {
    // Keep the digest stable even when another workspace member enables
    // serde_json's preserve_order feature.
    let mut canonical = value.clone();
    canonical.sort_all_objects();
    Ok(hex::encode(Sha256::digest(serde_json::to_vec(&canonical)?)))
}

fn metadata_identity(value: &Value) -> Result<u64> {
    value
        .as_u64()
        .filter(|id| *id > 0 && *id <= 9_007_199_254_740_991)
        .ok_or_else(|| {
            PortcoveError::verification("observation identity is not a positive safe integer")
        })
}

fn release_identity(release: &ObservedRelease) -> ObservedReleaseIdentity {
    ObservedReleaseIdentity {
        id: release.id,
        tag: release.provider.tag_name.clone(),
        published_at: release.provider.published_at.clone(),
        provider_prerelease: release.provider.prerelease,
    }
}

fn observation_timestamp(value: &Value) -> Option<time::OffsetDateTime> {
    value.as_str().and_then(|value| {
        time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339).ok()
    })
}

// Provider paths may escape a literal '+' (or another byte) in a release
// component. Compare exactly one decoding within each existing path segment;
// an encoded separator must never create a new repository or release boundary.
pub(crate) fn encoded_segment_matches(encoded: &str, expected: &str) -> bool {
    let mut bytes = encoded.bytes();
    for expected in expected.bytes() {
        let Some(mut observed) = bytes.next() else {
            return false;
        };
        if observed == b'%' {
            let (Some(high), Some(low)) = (bytes.next(), bytes.next()) else {
                return false;
            };
            let (Some(high), Some(low)) = ((high as char).to_digit(16), (low as char).to_digit(16))
            else {
                return false;
            };
            observed = ((high << 4) | low) as u8;
        }
        if observed != expected {
            return false;
        }
    }
    bytes.next().is_none()
}

fn validate_facts(facts: &Value, port: &PortDefinition, repository_id: u64) -> Result<()> {
    if repository_id == 0
        || facts["repository"]["id"].as_u64() != Some(repository_id)
        || facts["repository"]["full_name"].as_str() != Some(port.release.repository.as_str())
        || !facts["repository"]["archived"].is_boolean()
    {
        return Err(PortcoveError::verification(
            "observation repository identity differs from the configured scope",
        ));
    }
    let releases = facts["releases"]
        .as_array()
        .filter(|items| items.len() <= 1000)
        .ok_or_else(|| PortcoveError::verification("observation release list exceeds its bound"))?;
    let mut release_ids = HashSet::new();
    let mut asset_ids = HashSet::new();
    for release in releases {
        if !release["draft"].is_boolean()
            || !release["prerelease"].is_boolean()
            || observation_timestamp(&release["created_at"]).is_none()
            || (release["draft"] != true
                && observation_timestamp(&release["published_at"]).is_none())
        {
            return Err(PortcoveError::verification(
                "observation release flags or clocks are invalid",
            ));
        }
        if !release_ids.insert(metadata_identity(&release["id"])?) {
            return Err(PortcoveError::verification(
                "observation repeated a release identity",
            ));
        }
        let tag = release["tag_name"]
            .as_str()
            .filter(|tag| !tag.is_empty() && tag.len() <= 255 && !tag.chars().any(char::is_control))
            .ok_or_else(|| PortcoveError::verification("observation release tag is invalid"))?;
        let assets = release["assets"]
            .as_array()
            .filter(|items| items.len() <= 1000)
            .ok_or_else(|| {
                PortcoveError::verification("observation asset list exceeds its bound")
            })?;
        for asset in assets {
            if observation_timestamp(&asset["created_at"]).is_none()
                || observation_timestamp(&asset["updated_at"]).is_none()
            {
                return Err(PortcoveError::verification(
                    "observation asset clocks are invalid",
                ));
            }
            if !asset_ids.insert(metadata_identity(&asset["id"])?) {
                return Err(PortcoveError::verification(
                    "observation repeated an asset identity",
                ));
            }
            let name = asset["name"]
                .as_str()
                .filter(|name| {
                    !name.is_empty()
                        && !name.chars().any(char::is_control)
                        && name.len() <= 255
                        && !name.contains(['/', '\\'])
                        && *name != "."
                        && *name != ".."
                })
                .ok_or_else(|| {
                    PortcoveError::verification("observation asset filename is invalid")
                })?;
            let url = asset["browser_download_url"]
                .as_str()
                .and_then(|url| reqwest::Url::parse(url).ok())
                .ok_or_else(|| PortcoveError::verification("observation asset URL is invalid"))?;
            let repository = port.release.repository.split('/').collect::<Vec<_>>();
            let mut segments = url.path_segments().into_iter().flatten();
            let path_matches = repository
                .iter()
                .copied()
                .chain(["releases", "download", tag, name])
                .all(|expected| {
                    segments
                        .next()
                        .is_some_and(|observed| encoded_segment_matches(observed, expected))
                })
                && segments.next().is_none();
            if url.scheme() != "https"
                || url.host_str() != Some("github.com")
                || url.port().is_some()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
                || repository.len() != 2
                || !path_matches
                || asset["state"].as_str() != Some("uploaded")
                || asset["size"]
                    .as_u64()
                    .is_none_or(|size| size > 9_007_199_254_740_991)
            {
                return Err(PortcoveError::verification(
                    "observation asset escaped its release scope",
                ));
            }
        }
    }
    if let Some(sidecars) = facts.get("checksum_sidecars") {
        let sidecars = sidecars
            .as_array()
            .filter(|a| a.len() <= 128)
            .ok_or_else(|| PortcoveError::verification("invalid checksum observation list"))?;
        let mut identities = HashSet::new();
        let mut total = 0usize;
        for sidecar in sidecars {
            let release_id = metadata_identity(&sidecar["release_id"])?;
            let asset_id = metadata_identity(&sidecar["asset_id"])?;
            let text = sidecar["text"]
                .as_str()
                .ok_or_else(|| PortcoveError::verification("invalid checksum text"))?;
            total = total.saturating_add(text.len());
            if sidecar.as_object().is_none_or(|o| o.len() != 3)
                || !identities.insert(asset_id)
                || text.len() > super::CHECKSUM_MAX_BYTES
                || total > 16 * 1024 * 1024
                || !releases.iter().any(|release| {
                    release["id"] == release_id
                        && release["assets"].as_array().is_some_and(|assets| {
                            assets.iter().any(|asset| asset["id"] == asset_id)
                        })
                })
            {
                return Err(PortcoveError::verification(
                    "checksum observation escaped its asset scope or bound",
                ));
            }
        }
    }
    Ok(())
}

fn observation_asset_coverage(document: &Value) -> Result<Option<HashSet<u64>>> {
    if document["format"] == 1 {
        return Ok(None);
    }
    let coverage = document["coverage"]
        .as_object()
        .ok_or_else(|| PortcoveError::verification("scoped observation is missing coverage"))?;
    if coverage.len() != 3
        || coverage.get("kind").and_then(Value::as_str) != Some("channel-candidate-assets")
        || coverage
            .get("complete_release_headers")
            .and_then(Value::as_bool)
            != Some(true)
    {
        return Err(PortcoveError::verification(
            "scoped observation coverage is invalid",
        ));
    }
    let releases = document["facts"]["releases"].as_array().ok_or_else(|| {
        PortcoveError::verification("scoped observation release headers are invalid")
    })?;
    let ids = coverage
        .get("asset_release_ids")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            PortcoveError::verification("scoped observation asset coverage is invalid")
        })?;
    if ids.len() > releases.len() {
        return Err(PortcoveError::verification(
            "scoped observation coverage exceeds its release headers",
        ));
    }
    let mut covered = HashSet::new();
    for value in ids {
        let id = metadata_identity(value)?;
        if !covered.insert(id)
            || !releases
                .iter()
                .any(|release| release["id"].as_u64() == Some(id))
        {
            return Err(PortcoveError::verification(
                "scoped observation repeats or invents asset coverage",
            ));
        }
    }
    for release in releases {
        let id = metadata_identity(&release["id"])?;
        if !covered.contains(&id)
            && release["assets"]
                .as_array()
                .is_none_or(|assets| !assets.is_empty())
        {
            return Err(PortcoveError::verification(
                "unassessed release assets must be empty",
            ));
        }
    }
    Ok(Some(covered))
}

fn project_channel(
    port: &PortDefinition,
    releases: &[ObservedRelease],
    facts: &Value,
    covered_assets: Option<&HashSet<u64>>,
    platform: Platform,
    channel: ReleaseChannel,
) -> ChannelObservation {
    let latest = releases.iter().find(|release| !release.provider.draft);
    let candidate = select_observation_channel_candidate(
        releases,
        channel,
        port.release.rolling_tag.as_deref(),
        |release| {
            !release.provider.draft
                && super::github_tag_in_stream(port, platform, &release.provider.tag_name)
                && super::reviewed_release_eligible(port, platform, &release.provider)
                // Uncollected assets cannot establish that this release belongs
                // to another platform's stream. Stop at that unknown candidate.
                && (covered_assets.is_some_and(|covered| !covered.contains(&release.id))
                    || super::native_release_applies_to_platform(port, platform, &release.provider))
        },
        |release| super::reviewed_is_beta_release(port, platform, &release.provider),
        |release| release.provider.tag_name.as_str(),
    );
    let mut output = ChannelObservation {
        platform,
        channel,
        latest_observed: latest.map(release_identity),
        channel_candidate: candidate.map(release_identity),
        latest_eligible: None,
        reviewed_fallback: None,
        hold_reasons: Vec::new(),
        route_holds: Vec::new(),
        selected_artifact: None,
        checksum_sources: Vec::new(),
    };
    if !port.channels.contains(&channel) {
        output.hold_reasons.push("channel-not-offered".into());
    }
    let Some(candidate) = candidate else {
        output
            .hold_reasons
            .push("no-published-channel-candidate".into());
        return output;
    };
    if !output.hold_reasons.is_empty() {
        return output;
    }
    if covered_assets.is_some_and(|covered| !covered.contains(&candidate.id)) {
        output
            .hold_reasons
            .push("release-asset-observation-incomplete".into());
        output.route_holds.push(RouteHold::IncompleteCoverage);
        return output;
    }
    let asset = match choose_asset(port, platform, &candidate.provider.assets) {
        Ok(asset) => asset,
        Err(_) => {
            output
                .hold_reasons
                .push("asset-missing-or-ambiguous".into());
            return output;
        }
    };
    let mut checksum = asset.digest.as_deref().and_then(parse_digest);
    if checksum.is_none() {
        let (exact, sources) = match super::checksum_sidecars(&candidate.provider.assets, asset) {
            Ok(selected) => selected,
            Err(_) => {
                output.hold_reasons.push("checksum-source-limit".into());
                return output;
            }
        };
        let mut incomplete = false;
        for source in sources {
            let id = source.id.expect("validated identity");
            let observed = facts["checksum_sidecars"].as_array().and_then(|items| {
                items
                    .iter()
                    .find(|item| item["release_id"] == candidate.id && item["asset_id"] == id)
            });
            let Some(text) = observed.and_then(|item| item["text"].as_str()) else {
                output.checksum_sources.push(ObservedChecksumSource {
                    release_id: candidate.id,
                    asset_id: id,
                });
                incomplete = true;
                continue;
            };
            if super::merge_checksum_entries(text, &asset.name, exact, &mut checksum).is_err() {
                output.hold_reasons.push("checksum-ambiguity".into());
                return output;
            }
        }
        if incomplete {
            output
                .hold_reasons
                .push("checksum-observation-incomplete".into());
            return output;
        }
    }
    let Some(sha256) = checksum else {
        output
            .hold_reasons
            .push("authenticated-digest-requires-further-resolution".into());
        return output;
    };
    let restrictions = crate::acquisition_restriction::EffectiveRestrictions::managed_only(port);
    let install = crate::RestrictedOperation::Install;
    let (candidate, asset, sha256) = if restrictions
        .artifact_exclusion(install, &candidate.provider.tag_name, &sha256)
        .is_some()
    {
        output
            .hold_reasons
            .push("reviewed-artifact-excluded".into());
        let fallback = select_observation_channel_candidate(
            releases,
            channel,
            port.release.rolling_tag.as_deref(),
            |release| {
                !release.provider.draft
                    && super::github_tag_in_stream(port, platform, &release.provider.tag_name)
                    && super::reviewed_release_eligible(port, platform, &release.provider)
                    && (covered_assets.is_some_and(|covered| !covered.contains(&release.id))
                        || (super::native_release_applies_to_platform(
                            port,
                            platform,
                            &release.provider,
                        ) && choose_asset(port, platform, &release.provider.assets)
                            .ok()
                            .is_some_and(|asset| {
                                restrictions
                                    .permitted_artifacts(
                                        install,
                                        crate::acquisition_restriction::Knowledge::Known(platform),
                                    )
                                    .any(|artifact| artifact.version == release.provider.tag_name)
                                    && (asset.digest.as_deref().and_then(parse_digest).is_none()
                                        || super::reviewed_fallback_digest(
                                            &restrictions,
                                            &release.provider,
                                            asset,
                                        )
                                        .is_some())
                            })))
            },
            |release| super::reviewed_is_beta_release(port, platform, &release.provider),
            |release| release.provider.tag_name.as_str(),
        );
        let Some(fallback) = fallback else {
            output.hold_reasons.push("no-reviewed-fallback".into());
            return output;
        };
        output.reviewed_fallback = Some(release_identity(fallback));
        if covered_assets.is_some_and(|covered| !covered.contains(&fallback.id)) {
            output
                .hold_reasons
                .push("release-asset-observation-incomplete".into());
            output.route_holds.push(RouteHold::IncompleteCoverage);
            return output;
        }
        let asset = choose_asset(port, platform, &fallback.provider.assets)
            .expect("reviewed fallback has a selected asset");
        let Some(digest) =
            super::reviewed_fallback_digest(&restrictions, &fallback.provider, asset)
        else {
            output
                .hold_reasons
                .push("reviewed-fallback-checksum-requires-further-resolution".into());
            return output;
        };
        (fallback, asset, digest)
    } else {
        (candidate, asset, sha256)
    };
    let raw = facts["releases"]
        .as_array()
        .expect("validated list")
        .iter()
        .find(|raw| raw["id"] == candidate.id)
        .expect("decoded release");
    let declared = reviewed_selector_matches(port, platform, &asset.name);
    let fact = artifact_fact(port, asset, Some(&sha256), declared.then_some(platform));
    // Selection without a matching reviewed selector stays as it is today; its
    // fact records only non-authorizing provenance and holds nothing yet.
    if (fact.source.authorizes() || fact.contradictory)
        && let Some(hold) = runtime_hold(&fact, platform)
    {
        output.hold_reasons.push(hold.as_str().into());
        output.route_holds.push(hold);
        output.selected_artifact = Some(fact);
        return output;
    }
    let asset_id = raw["assets"]
        .as_array()
        .expect("validated assets")
        .iter()
        .find(|raw| {
            raw["name"] == asset.name && raw["browser_download_url"] == asset.browser_download_url
        })
        .expect("decoded asset")["id"]
        .as_u64()
        .expect("validated identity");
    output.selected_artifact = Some(fact);
    output.latest_eligible = Some(ObservedResolution {
        release_id: candidate.id,
        asset_id,
        release: ResolvedRelease {
            version: candidate.provider.tag_name.clone(),
            channel,
            published_at: candidate.provider.published_at.clone(),
            asset: ReleaseAsset {
                name: asset.name.clone(),
                url: asset.browser_download_url.clone(),
                size: asset.size,
                sha256,
            },
            uploader_continuity: None,
        },
    });
    output
}

/// Whether a reviewed selector of this route, not generic filename scoring,
/// chose the asset: every reviewed asset hint for the platform matched, or the
/// platform has a curated pin.
fn reviewed_selector_matches(port: &PortDefinition, platform: Platform, name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    port.release.curated.contains_key(&platform)
        || port
            .release
            .asset_hints
            .get(&platform)
            .is_some_and(|hints| {
                !hints.is_empty()
                    && hints
                        .iter()
                        .all(|hint| name.contains(&hint.to_ascii_lowercase()))
            })
}

/// Typed facts for one asset from every source this slice can consult. The
/// catalog's reviewed selectors are a stable declaration only for the asset
/// they choose on `declared`.
fn artifact_fact(
    port: &PortDefinition,
    asset: &super::GithubAsset,
    sha256: Option<&str>,
    declared: Option<Platform>,
) -> ArtifactFact {
    let claims = sha256
        .and_then(|sha256| structured_claim(port, sha256))
        .into_iter()
        .chain(declared.map(declared_runtime))
        .chain([suggest_from_filename(&asset.name).claim()])
        .collect::<Vec<_>>();
    assign_role(
        AssetIdentity {
            asset_id: asset.id.expect("validated identity"),
            name: &asset.name,
            size: asset.size,
            sha256,
        },
        &claims,
    )
}

fn release_facts(
    port: &PortDefinition,
    release: &ObservedRelease,
    covered_assets: Option<&HashSet<u64>>,
) -> ObservedReleaseFacts {
    let assets_complete = covered_assets.is_none_or(|covered| covered.contains(&release.id));
    ObservedReleaseFacts {
        release_id: release.id,
        tag: release.provider.tag_name.clone(),
        published_at: release.provider.published_at.clone(),
        provider_prerelease: release.provider.prerelease,
        assets_complete,
        artifacts: if assets_complete {
            release
                .provider
                .assets
                .iter()
                .map(|asset| {
                    let digest = asset.digest.as_deref().and_then(parse_digest);
                    artifact_fact(port, asset, digest.as_deref(), None)
                })
                .collect()
        } else {
            Vec::new()
        },
    }
}

/// Interpret an inert observation using the same channel and asset rules as
/// release resolution. This grants no acquisition, catalog or install trust.
pub fn inspect_upstream_observation(
    port: &PortDefinition,
    repository_id: u64,
    path: &Path,
) -> Result<UpstreamObservationReport> {
    if port.release.provider != ReleaseSource::Github {
        return Err(PortcoveError::unsupported(
            "bounded observation currently supports GitHub only",
        ));
    }
    let bytes = read_bounded_regular(path, 32 * 1024 * 1024)?;
    let document: Value = serde_json::from_slice(&bytes)?;
    if (document["format"] != 1 && document["format"] != 2)
        || document["authority"] != "provider-observation-only"
        || document["port_id"] != port.id
    {
        return Err(PortcoveError::verification(
            "observation format or port identity is invalid",
        ));
    }
    let started = observation_timestamp(&document["started_at"]);
    let completed = observation_timestamp(&document["completed_at"]);
    if started.is_none() || completed.is_none() || started > completed {
        return Err(PortcoveError::verification(
            "observation interval is invalid",
        ));
    }
    let facts = &document["facts"];
    let digest = json_digest(facts)?;
    if document["facts_sha256"] != digest {
        return Err(PortcoveError::verification(
            "observation facts digest differs",
        ));
    }
    validate_facts(facts, port, repository_id)?;
    let covered_assets = observation_asset_coverage(&document)?;
    let releases: Vec<ObservedRelease> = serde_json::from_value(facts["releases"].clone())?;
    let projections = port
        .platforms
        .iter()
        .flat_map(|platform| {
            [
                ReleaseChannel::Stable,
                ReleaseChannel::Beta,
                ReleaseChannel::Rolling,
            ]
            .map(|channel| {
                project_channel(
                    port,
                    &releases,
                    facts,
                    covered_assets.as_ref(),
                    *platform,
                    channel,
                )
            })
        })
        .collect::<Vec<ChannelObservation>>();
    // Coverage states provider paging and collection. Core accepts only
    // observations with complete release-header paging (a scoped observation
    // must state `complete_release_headers`), so an accepted observation is
    // complete. Selection-scoped asset gaps stay per-projection
    // `incomplete-coverage` holds on an otherwise accepted observation.
    let coverage = Coverage::Complete;
    let catalog_definition_sha256 = crate::catalog::observation_definition_sha256(port)?;
    let observed_at: String = document["completed_at"]
        .as_str()
        .expect("validated clock")
        .into();
    // Facts for the releases a projection observed: each latest observed,
    // channel candidate and eligible release. This bounds the report by the
    // projections instead of the whole provider history.
    let observed = projections
        .iter()
        .flat_map(|projection| {
            [
                projection
                    .latest_observed
                    .as_ref()
                    .map(|release| release.id),
                projection
                    .channel_candidate
                    .as_ref()
                    .map(|release| release.id),
                projection
                    .reviewed_fallback
                    .as_ref()
                    .map(|release| release.id),
                projection
                    .latest_eligible
                    .as_ref()
                    .map(|resolution| resolution.release_id),
            ]
        })
        .flatten()
        .collect::<HashSet<_>>();
    let release_facts = releases
        .iter()
        .filter(|release| observed.contains(&release.id))
        .map(|release| release_facts(port, release, covered_assets.as_ref()))
        .collect();
    Ok(UpstreamObservationReport {
        format: 1,
        engine_api_schema_version: API_SCHEMA_VERSION,
        port_id: port.id.clone(),
        repository_id,
        adapter: port.adapter,
        fact_provenance: FactProvenance {
            observed_at: observed_at.clone(),
            fresh_until: None,
            coverage,
            parser: "portcove-core-upstream-observation".into(),
            parser_version: OBSERVATION_PARSER_VERSION,
            facts_sha256: digest.clone(),
            catalog_definition_sha256: catalog_definition_sha256.clone(),
            last_good: None,
        },
        release_facts,
        facts_sha256: digest,
        catalog_definition_sha256,
        observed_at,
        eligibility_scope: if covered_assets.is_some() {
            "core-release-metadata-scoped-assets"
        } else {
            "core-release-metadata"
        }
        .into(),
        evidence: ObservationEvidence {
            provider_authenticated: false,
            artifact_bytes_verified: false,
            catalog_admission_assessed: false,
        },
        projections,
    })
}

#[cfg(test)]
#[path = "observation_tests.rs"]
mod tests;
