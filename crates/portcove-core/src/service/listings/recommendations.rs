//! Shared Core query used by CLI and Desktop. Network work is limited to the
//! existing scoped provider on explicit refresh or changed accepted definition/update input.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, OnceLock};

use crate::game_recommendations::*;
use crate::host_preferences::recommendations::{
    RecommendationHistory, ReleaseObservation, ReleaseObservationPatch,
};
use crate::{
    HostPreferenceStore, Platform, PortAction, PortActionAvailability, PortDefinition, PortStatus,
    PortcoveError, PortcoveService, RecommendationCandidate, RecommendationContext,
    RecommendationOperationEligibility as Eligibility, RecommendationScope, ReleaseChannel,
    ReleaseSource, Result,
};

const MAX_ASSESSED_PORTS: usize = 64;
const MAX_MEMOIZED_ASSESSMENTS: usize = 8;
static ASSESSMENTS: OnceLock<Mutex<BTreeMap<String, crate::PortRecommendationAssessment>>> =
    OnceLock::new();

struct PreparedPort {
    listing: crate::PortListing,
    port: Option<PortDefinition>,
    status: Option<PortStatus>,
    definition_id: Option<String>,
    observation_key: Option<String>,
    pinned: Option<ComparisonRelease>,
    metadata: crate::game_recommendations::metadata::NormalizedMetadata,
}

impl PortcoveService {
    /// Discover alternatives without changing installs, selected implementations,
    /// source registrations, saves, channels or pins. Advisory observations are
    /// retained only through the existing host preference owner.
    pub async fn compare_game_ports(
        &self,
        request: &GameComparisonRequest,
        preferences: &HostPreferenceStore,
    ) -> Result<GameComparison> {
        let observed_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| PortcoveError::state("clock precedes Unix epoch"))?
            .as_secs();
        self.compare_game_ports_at(request, preferences, observed_at)
            .await
    }

    // Clock injection is internal; callers can replay assessment time but cannot
    // timestamp collection or poison retained history with a future observation.
    async fn compare_game_ports_at(
        &self,
        request: &GameComparisonRequest,
        preferences: &HostPreferenceStore,
        observed_at: u64,
    ) -> Result<GameComparison> {
        let evaluated_at = request.evaluated_at.unwrap_or(observed_at);
        evaluation_time(request)?;
        if evaluated_at > observed_at {
            return Err(PortcoveError::usage(
                "comparison evaluation time is in the future",
            ));
        }
        let platform = request.platform.map_or_else(Platform::current, Ok)?;
        let environment_id = request
            .environment_id
            .clone()
            .unwrap_or_else(|| "unqualified-host".into());
        let catalog = self
            .catalog_with_registered_listings(self.catalog.clone(), &self.library.connection()?)?;
        let anchor = catalog.listing(&request.port_id)?;
        let original = original_game(&catalog, anchor);
        let game_id = original.map(|game| game.id.clone());
        let mut listings = catalog
            .listings()
            .iter()
            .filter(|listing| {
                listing.id == anchor.id
                    || game_id.as_ref().is_some_and(|id| {
                        original_game(&catalog, listing).is_some_and(|other| other.id == *id)
                    })
            })
            .cloned()
            .collect::<Vec<_>>();
        listings.sort_by(|left, right| left.id.cmp(&right.id));
        listings.dedup_by(|left, right| left.id == right.id);
        let mut limitations = Vec::new();
        let mut editions = BTreeMap::<String, ComparisonEdition>::new();
        let mut ambiguous_editions = BTreeSet::new();
        for listing in &listings {
            if let Some(game) = original_game(&catalog, listing) {
                for edition in &game.source_editions {
                    let value = ComparisonEdition {
                        id: edition.id.clone(),
                        title: edition.title.clone(),
                        system: edition.system.clone(),
                        evidence_urls: edition.evidence_urls.clone(),
                    };
                    if let Some(prior) = editions.get_mut(&edition.id) {
                        if prior.title != value.title || prior.system != value.system {
                            ambiguous_editions.insert(edition.id.clone());
                        }
                        prior.evidence_urls.extend(value.evidence_urls);
                        prior.evidence_urls.sort();
                        prior.evidence_urls.dedup();
                    } else {
                        editions.insert(edition.id.clone(), value);
                    }
                }
            }
        }
        let edition_id = request.edition_id.clone().or_else(|| {
            (editions.len() == 1)
                .then(|| editions.keys().next().cloned())
                .flatten()
        });
        if game_id.is_none() {
            limitations.push(
                "No explicit game relationship is available; the ordinary project remains visible."
                    .into(),
            );
        }
        if edition_id
            .as_ref()
            .is_none_or(|id| !editions.contains_key(id) || ambiguous_editions.contains(id))
        {
            limitations.push("Choose an unambiguous source edition before comparing quality; editions are not interchangeable.".into());
        }
        if environment_id == "unqualified-host" {
            limitations.push("Performance reports are used only for the recorded setup you choose. Other reports for this exact release are used for every device on this platform; they don’t confirm your device.".into());
        }
        let mut source_profile_ids = request.source_profile_ids.clone().unwrap_or_default();
        // Unreadable registrations prove nothing about missing originals, so no
        // candidate may receive conditional advice from them.
        let mut sources_unreadable = false;
        if request.source_profile_ids.is_none() {
            match self.library.sources() {
                Ok(sources) => {
                    source_profile_ids.extend(sources.into_iter().map(|source| source.profile_id))
                }
                Err(_) => {
                    sources_unreadable = true;
                    limitations.push(
                    "Selected source context could not be read; no source readiness is inferred."
                        .into(),
                    )
                }
            }
        }
        source_profile_ids.insert("no-original-files".into());
        let library_id = self.library.identity()?;
        // Only this comparison's release slots and this game's accepted
        // history are read; other games' rows cannot withhold this guidance.
        let mut slot_keys = Vec::new();
        let mut slot_key_by_port = BTreeMap::new();
        for listing in listings.iter().take(MAX_ASSESSED_PORTS) {
            if let Ok(port) = self.catalog.port(&listing.id) {
                let channel = self.status(&listing.id).ok().map_or_else(
                    || super::super::default_channel(port),
                    |status| status.channel,
                );
                let key = ReleaseObservation::key(&port.id, platform, channel)?;
                slot_key_by_port.insert(port.id.clone(), (key.clone(), channel));
                slot_keys.push(key);
            }
        }
        let (mut history, mut history_available) = match preferences.recommendation_history_for(
            &library_id,
            &slot_keys,
            game_id.as_deref(),
        ) {
            Ok(history) => (history, true),
            Err(_) => (RecommendationHistory::default(), false),
        };
        let organization = preferences.library_organization(&library_id).ok();
        let mut prepared = Vec::new();
        let mut patches = Vec::new();
        let mut regressions = Vec::new();
        let mut known_failures = Vec::new();
        let mut corrections = Vec::new();
        for (index, listing) in listings.into_iter().enumerate() {
            let port = self.catalog.port(&listing.id).ok().cloned();
            let status = self.status(&listing.id).ok();
            let mut definition_id = None;
            let mut observation_key = None;
            let mut pinned = None;
            let metadata = port
                .as_ref()
                .map(|port| normalize(port, evaluated_at))
                .unwrap_or_else(|| {
                    crate::game_recommendations::metadata::empty(
                        RecommendationMetadataState::Missing,
                    )
                });
            regressions.extend(metadata.regressions.iter().cloned());
            // Portcove's reviewed known failures are material regressions of
            // the port on this platform. The signed catalog keeps their records,
            // so they are observed on every comparison and never written to
            // retained history, whose copies could not be cleared once they diverged.
            if let (Some(port), Some(game), Some(edition)) =
                (port.as_ref(), game_id.as_deref(), edition_id.as_deref())
            {
                known_failures.extend(crate::game_recommendations::qualification_regressions(
                    self.catalog.source_catalog(),
                    port,
                    game,
                    edition,
                    platform,
                    &environment_id,
                ));
            }
            corrections.extend(metadata.corrections.iter().cloned());
            if let Some(port) = port.as_ref().filter(|_| index < MAX_ASSESSED_PORTS) {
                let mut definition = serde_json::to_value(port)?;
                if let Some(presentation) = definition
                    .get_mut("presentation")
                    .and_then(serde_json::Value::as_object_mut)
                {
                    presentation.remove("recommendation");
                }
                let definition = fingerprint(&definition)?;
                // The channel and slot read for this comparison; a concurrent
                // channel change is picked up by the next comparison, never
                // mixed into this one's key, pin or stored observation.
                let (key, channel) = match slot_key_by_port.get(&port.id) {
                    Some((key, channel)) => (key.clone(), *channel),
                    None => {
                        let channel = status.as_ref().map_or_else(
                            || super::super::default_channel(port),
                            |status| status.channel,
                        );
                        (
                            ReleaseObservation::key(&port.id, platform, channel)?,
                            channel,
                        )
                    }
                };
                let prior = history.releases.get(&key);
                // A stored update is an invalidation signal, not an artifact fact:
                // legacy update snapshots do not bind a platform or definition.
                let update_input = status
                    .as_ref()
                    .and_then(|status| status.last_update_check.as_ref())
                    .map(fingerprint)
                    .transpose()?;
                let definition_changed = prior.is_some_and(|old| {
                    old.attempted_definition_id
                        .as_ref()
                        .unwrap_or(&old.definition_id)
                        != &definition
                });
                let affected = definition_changed
                    || (update_input.is_some()
                        && prior.is_none_or(|old| old.update_input_id != update_input));
                pinned = pinned_release(port, channel, platform);
                if let Some(release) = pinned.as_ref()
                    && prior.is_none_or(|old| old.last_attempt_at <= observed_at)
                    && prior.is_none_or(|old| {
                        old.definition_id != definition
                            || old.release.as_ref() != Some(release)
                            || old.failed
                    })
                {
                    let changed = prior
                        .and_then(|old| old.release.as_ref())
                        .map(ComparisonRelease::identity)
                        .transpose()?
                        != Some(release.identity()?);
                    patches.push(ReleaseObservationPatch {
                        key: key.clone(),
                        expected: prior.cloned(),
                        observed: ReleaseObservation {
                            port_id: port.id.clone(),
                            platform,
                            channel,
                            definition_id: definition.clone(),
                            attempted_definition_id: Some(definition.clone()),
                            update_input_id: update_input.clone(),
                            release: Some(release.clone()),
                            last_success_at: None,
                            last_attempt_at: observed_at,
                            changed_at: if changed {
                                Some(observed_at)
                            } else {
                                prior.and_then(|old| old.changed_at)
                            },
                            failed: false,
                        },
                    });
                }
                if pinned.is_none()
                    && port.platforms.contains(&platform)
                    && port.release.provider != ReleaseSource::UserPrepared
                    && (request.refresh || affected)
                {
                    let release = self
                        .resolve_release(port, channel, platform)
                        .await
                        .map(|resolved| ComparisonRelease::from_release(&resolved.release))
                        .and_then(|release| {
                            if release.valid() {
                                Ok(release)
                            } else {
                                Err(PortcoveError::verification(
                                    "provider did not identify exact artifact bytes",
                                ))
                            }
                        });
                    let mut observed = prior.cloned().unwrap_or(ReleaseObservation {
                        port_id: port.id.clone(),
                        platform,
                        channel,
                        definition_id: definition.clone(),
                        attempted_definition_id: None,
                        update_input_id: None,
                        release: None,
                        last_success_at: None,
                        last_attempt_at: observed_at,
                        changed_at: None,
                        failed: false,
                    });
                    // A historical query cannot rewrite later observation memory.
                    if prior.is_none_or(|old| old.last_attempt_at <= observed_at) {
                        observed.last_attempt_at = observed_at;
                        observed.attempted_definition_id = Some(definition.clone());
                        observed.update_input_id = update_input;
                        match release {
                            Ok(release) => {
                                if observed
                                    .release
                                    .as_ref()
                                    .map(ComparisonRelease::identity)
                                    .transpose()?
                                    != Some(release.identity()?)
                                {
                                    observed.changed_at = Some(observed_at);
                                }
                                observed.release = Some(release);
                                observed.last_success_at = Some(observed_at);
                                observed.definition_id = definition.clone();
                                observed.failed = false;
                            }
                            Err(_) => observed.failed = true,
                        }
                        patches.push(ReleaseObservationPatch {
                            key: key.clone(),
                            expected: prior.cloned(),
                            observed,
                        });
                    }
                }
                definition_id = Some(definition);
                observation_key = Some(key);
            }
            prepared.push(PreparedPort {
                listing,
                port,
                status,
                definition_id,
                observation_key,
                pinned,
                metadata,
            });
        }
        if prepared.len() > MAX_ASSESSED_PORTS {
            limitations.push("This comparison exceeds the bounded assessment inventory; every alternative remains listed, but no default is selected.".into());
        }
        if history_available
            && (!patches.is_empty() || !regressions.is_empty() || !corrections.is_empty())
        {
            match preferences.retain_recommendation_observations(
                &library_id,
                patches,
                &regressions,
                &corrections,
                &slot_keys,
                game_id.as_deref(),
            ) {
                Ok(current) => history = current,
                Err(_) => history_available = false,
            }
        }
        if !history_available {
            limitations.push("Retained recommendation history is unavailable. Recommendations are withheld; ordinary operations are unchanged.".into());
        }
        let mut rows = Vec::new();
        let mut candidates = Vec::new();
        let assessment_incomplete = prepared.len() > MAX_ASSESSED_PORTS;
        for (index, prepared) in prepared.into_iter().enumerate() {
            let current_game = original_game(&catalog, &prepared.listing);
            let edition_ids: Vec<String> = current_game
                .map(|game| {
                    game.source_editions
                        .iter()
                        .map(|edition| edition.id.clone())
                        .collect()
                })
                .unwrap_or_default();
            let observation = prepared
                .observation_key
                .as_ref()
                .and_then(|key| history.releases.get(key));
            let (offered, freshness) =
                offered_release(&prepared, observation, platform, evaluated_at);
            let mut operation =
                operation_eligibility(&prepared, offered.as_ref(), platform, &source_profile_ids);
            let mut row_limits = Vec::new();
            if matches!(
                freshness.state,
                ComparisonReleaseState::CollectionFailed
                    | ComparisonReleaseState::DefinitionChanged
            ) {
                row_limits.push("Retained release information is not a successful current check; it cannot justify a new default.".into());
            }
            if prepared.metadata.state != RecommendationMetadataState::Available {
                row_limits.push("No usable optional quality observations are available. Catalog inclusion and successful setup are not gameplay qualification.".into());
            }
            let followed = organization
                .as_ref()
                .is_some_and(|record| record.followed_port_ids.contains(&prepared.listing.id));
            let notice = organization
                .as_ref()
                .filter(|_| followed)
                .and_then(|record| {
                    let release = offered.as_ref()?;
                    let identity = release.identity().ok()?;
                    let observed_at = freshness.offered_identity_changed_at?;
                    let choice = record.update_notices.get(&prepared.listing.id);
                    if choice.is_some_and(|choice| {
                        choice.paused
                            || choice.skipped_release.as_ref().is_some_and(|skip| {
                                skip.version == release.version
                                    && skip.artifact_sha256 == release.artifact_sha256
                            })
                    }) || record
                        .followed_release_acknowledgments
                        .get(&prepared.listing.id)
                        .is_some_and(|seen| seen.contains(&identity))
                    {
                        return None;
                    }
                    Some(ComparisonUpdateNotice {
                        identity,
                        version: release.version.clone(),
                        artifact_sha256: release.artifact_sha256.clone(),
                        observed_at,
                    })
                });
            let source_health = prepared
                .status
                .as_ref()
                .and_then(|status| status.readiness.as_ref())
                .and_then(|readiness| readiness.source);
            let installed = prepared
                .status
                .as_ref()
                .is_some_and(|status| status.active.is_some() || status.external_runtime.is_some());
            let launch_ready = prepared
                .status
                .as_ref()
                .and_then(|status| status.readiness.as_ref())
                .is_some_and(|readiness| readiness.launchable);
            let source_profiles = prepared
                .port
                .as_ref()
                .map(|port| {
                    [
                        port.source_profile.clone(),
                        port.bios_source_profile.clone(),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            if let (Some(game_id), Some(edition_id), Some(port), Some(release)) = (
                game_id.as_ref(),
                edition_id.as_ref(),
                prepared.port.as_ref(),
                offered.as_ref(),
            ) && index < MAX_ASSESSED_PORTS
                && editions.contains_key(edition_id)
                && !ambiguous_editions.contains(edition_id)
            {
                // A candidate from another edition remains visible, but never inherits
                // this edition's evidence or becomes an interchangeable recommendation.
                let candidate_edition = if edition_ids.contains(edition_id) {
                    edition_id.clone()
                } else {
                    edition_ids
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "unknown-edition".into())
                };
                let scope = RecommendationScope {
                    game_id: game_id.clone(),
                    edition_id: candidate_edition,
                    port_id: port.id.clone(),
                    release_id: release_id(release),
                    artifact_id: format!("sha256:{}", release.artifact_sha256),
                    platform,
                    environment_id: environment_id.clone(),
                    source_profile_id: port
                        .source_profile
                        .clone()
                        .unwrap_or_else(|| "no-original-files".into()),
                    route_id: route_id(port),
                };
                let assessment_operation = if !history_available
                    || sources_unreadable
                    || assessment_incomplete
                    || matches!(
                        prepared.metadata.state,
                        RecommendationMetadataState::Invalid
                            | RecommendationMetadataState::UnsupportedVersion
                    )
                    || matches!(
                        freshness.state,
                        ComparisonReleaseState::CollectionFailed
                            | ComparisonReleaseState::DefinitionChanged
                    ) {
                    Eligibility::Unknown { reason: "Optional recommendation evidence or current observation is unavailable; existing operation guards are unchanged.".into() }
                } else {
                    operation.clone()
                };
                // Portcove's own reviewed lifecycle qualification of this exact
                // artifact is setup evidence; authored metadata is unchanged.
                // A candidate from another edition never inherits this one's evidence.
                let mut evidence = prepared.metadata.evidence;
                if edition_ids.contains(edition_id) {
                    evidence.extend(crate::game_recommendations::qualification_setup_evidence(
                        self.catalog.source_catalog(),
                        &scope,
                    ));
                }
                candidates.push(RecommendationCandidate {
                    capabilities: capability_states(
                        &prepared.metadata.capabilities,
                        &scope,
                        evaluated_at,
                    ),
                    scope,
                    operation_eligibility: assessment_operation,
                    evidence,
                });
            }
            if prepared.port.is_none() {
                operation = Eligibility::Unknown {
                    reason: "Descriptive listing only; no managed operation is implied.".into(),
                };
            }
            rows.push(ComparisonPort {
                port_id: prepared.listing.id,
                name: prepared.listing.name,
                project_url: prepared.listing.project_url,
                edition_ids,
                declared_platforms: prepared.listing.platforms,
                source_profile_ids: source_profiles,
                metadata: prepared.metadata.state,
                offered_identity: offered
                    .as_ref()
                    .map(ComparisonRelease::identity)
                    .transpose()?,
                offered_release: offered,
                freshness,
                operation,
                source_health,
                installed,
                launch_ready,
                followed,
                update_notice: notice,
                limitations: row_limits,
            });
        }
        let input_id = fingerprint(&(
            crate::PORT_RECOMMENDATION_POLICY,
            &game_id,
            &edition_id,
            platform,
            &environment_id,
            &source_profile_ids,
            &request.required_capabilities,
            evaluated_at,
            &candidates,
            &history.regressions,
            &known_failures,
            &history.corrections,
            &rows,
            history_available,
        ))?;
        let assessment =
            if let (Some(game), Some(edition)) = (game_id.as_ref(), edition_id.as_ref()) {
                let input = crate::PortRecommendationInput {
                    policy_version: crate::PORT_RECOMMENDATION_POLICY.into(),
                    evidence_snapshot_id: input_id.clone(),
                    evaluated_at,
                    context: RecommendationContext {
                        game_id: game.clone(),
                        edition_id: edition.clone(),
                        platform,
                        environment_id: environment_id.clone(),
                        available_source_profiles: source_profile_ids.clone(),
                        required_capabilities: request.required_capabilities.clone(),
                    },
                    candidates,
                    retained_regressions: history.regressions,
                    observed_regressions: regressions.into_iter().chain(known_failures).collect(),
                    verified_corrections: history.corrections,
                };
                memoized(&input).ok()
            } else {
                None
            };
        // Player-readable names for condition profiles, from the catalog.
        let source_profile_labels = assessment
            .iter()
            .flat_map(|assessment| &assessment.candidates)
            .flat_map(|candidate| &candidate.conditions)
            .filter_map(|condition| match condition {
                crate::RecommendationCondition::RequiresOriginalFiles { source_profile_id } => self
                    .catalog
                    .source_profile(source_profile_id)
                    .ok()
                    .map(|profile| (source_profile_id.clone(), profile.label.clone())),
            })
            .collect::<BTreeMap<_, _>>();
        Ok(GameComparison {
            format_version: 1,
            policy_version: crate::PORT_RECOMMENDATION_POLICY.into(),
            game_id,
            edition_id,
            editions: editions.into_values().collect(),
            platform,
            environment_id,
            source_profile_ids,
            source_context_is_hypothetical: request.source_profile_ids.is_some(),
            source_profile_labels,
            required_capabilities: request.required_capabilities.clone(),
            evaluated_at,
            input_id,
            assessment,
            ports: rows,
            limitations,
        })
    }
}

fn original_game<'a>(
    catalog: &'a crate::Catalog,
    listing: &'a crate::PortListing,
) -> Option<&'a crate::OriginalGameIdentity> {
    catalog
        .port(&listing.id)
        .ok()
        .and_then(|port| port.presentation.as_ref())
        .and_then(|presentation| presentation.original_game.as_ref())
        .or(listing.original_game.as_ref())
}

fn pinned_release(
    port: &PortDefinition,
    channel: ReleaseChannel,
    platform: Platform,
) -> Option<ComparisonRelease> {
    let release = if port.release.provider == ReleaseSource::DirectManifest {
        crate::providers::resolve_direct(port, channel, platform)
            .ok()
            .map(|release| ComparisonRelease::from_release(&release))
    } else if port.release.provider == ReleaseSource::UserPrepared
        && port.channels.contains(&channel)
    {
        port.release
            .user_prepared
            .get(&platform)
            .map(|runtime| ComparisonRelease {
                version: runtime.version.clone(),
                channel,
                asset_name: runtime.archive_name.clone(),
                artifact_sha256: runtime.archive_sha256.clone(),
                size: runtime.archive_size,
                published_at: None,
            })
    } else {
        None
    };
    release.filter(ComparisonRelease::valid)
}

fn offered_release(
    prepared: &PreparedPort,
    observation: Option<&ReleaseObservation>,
    platform: Platform,
    at: u64,
) -> (Option<ComparisonRelease>, ComparisonFreshness) {
    let mut freshness = ComparisonFreshness {
        state: ComparisonReleaseState::Unobserved,
        last_successful_resolution_at: None,
        last_attempt_at: None,
        offered_identity_changed_at: None,
    };
    if let Some(release) = &prepared.pinned {
        freshness.state = ComparisonReleaseState::CatalogPinned;
        if let Some(observed) = observation.filter(|observed| {
            observed.last_attempt_at <= at
                && observed.release.as_ref() == Some(release)
                && prepared.definition_id.as_ref() == Some(&observed.definition_id)
        }) {
            freshness.last_attempt_at = Some(observed.last_attempt_at);
            freshness.offered_identity_changed_at = observed.changed_at;
        }
        // Catalog pins are declarations, not an invented successful upstream check.
        return (Some(release.clone()), freshness);
    }
    if prepared
        .port
        .as_ref()
        .is_some_and(|port| !port.platforms.contains(&platform))
    {
        freshness.state = ComparisonReleaseState::NotOffered;
        return (None, freshness);
    }
    let Some(observed) = observation.filter(|observed| observed.last_attempt_at <= at) else {
        return (None, freshness);
    };
    freshness.last_attempt_at = Some(observed.last_attempt_at);
    freshness.last_successful_resolution_at = observed.last_success_at;
    freshness.offered_identity_changed_at = observed.changed_at;
    freshness.state = if prepared.definition_id.as_ref() != Some(&observed.definition_id) {
        ComparisonReleaseState::DefinitionChanged
    } else if observed.failed {
        ComparisonReleaseState::CollectionFailed
    } else {
        ComparisonReleaseState::ProviderResolved
    };
    (observed.release.clone(), freshness)
}

fn operation_eligibility(
    prepared: &PreparedPort,
    offered: Option<&ComparisonRelease>,
    platform: Platform,
    registered_profiles: &BTreeSet<String>,
) -> Eligibility {
    if Platform::current().ok() != Some(platform) {
        return Eligibility::Unknown {
            reason: "Another platform's operation readiness has not been assessed on this host."
                .into(),
        };
    }
    let Some(status) = prepared.status.as_ref() else {
        return Eligibility::Unknown {
            reason: "We couldn’t check which actions are available for this game.".into(),
        };
    };
    let installed_offered = offered.is_some_and(|release| {
        status.active.as_ref().is_some_and(|install| {
            install.artifact.sha256 == release.artifact_sha256
                && install.version == release.version
                && install.channel == release.channel
        }) || status.external_runtime.as_ref().is_some_and(|install| {
            install.archive_sha256 == release.artifact_sha256
                && install.version == release.version
                && install.platform == platform
        })
    });
    let action = if installed_offered {
        PortAction::Launch
    } else if prepared
        .port
        .as_ref()
        .is_some_and(|port| port.release.provider == ReleaseSource::UserPrepared)
    {
        PortAction::RegisterExternal
    } else if status.active.is_some() {
        PortAction::Update
    } else {
        PortAction::Install
    };
    match status
        .port_actions
        .iter()
        .find(|assessment| assessment.action == action)
    {
        Some(assessment) if assessment.availability == PortActionAvailability::Allowed => {
            Eligibility::Allowed
        }
        Some(assessment)
            if matches!(
                assessment.availability,
                PortActionAvailability::Held | PortActionAvailability::NotOffered
            ) =>
        {
            Eligibility::Held {
                reason: comparison_action_reason(assessment).into(),
            }
        }
        // Only missing original files: advice can be conditional on them, while
        // setup, install and launch keep their own waiting state and guards.
        // Install only: a port that is not installed has no launch or update
        // blockers that a first-reported missing source could hide.
        Some(assessment)
            if action == PortAction::Install
                && assessment.availability == PortActionAvailability::Waiting
                && matches!(
                    assessment.reason,
                    crate::PortActionReason::MissingSource | crate::PortActionReason::MissingBios
                ) =>
        {
            // Every declared, still-unregistered profile, so registering the
            // first one listed never leaves a hidden second requirement.
            let source_profile_ids = prepared
                .port
                .as_ref()
                .map(|port| {
                    [
                        port.source_profile
                            .as_ref()
                            .filter(|_| !port.optional_game_source),
                        port.bios_source_profile.as_ref(),
                    ]
                    .into_iter()
                    .flatten()
                    .filter(|id| !registered_profiles.contains(*id))
                    .cloned()
                    .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Eligibility::AwaitingOriginalFiles {
                reason: comparison_action_reason(assessment).into(),
                source_profile_ids,
            }
        }
        Some(assessment) => Eligibility::Unknown {
            reason: comparison_action_reason(assessment).into(),
        },
        None => Eligibility::Unknown {
            reason: "No current operation assessment is available for this route.".into(),
        },
    }
}

fn comparison_action_reason(assessment: &crate::PortActionAssessment) -> &'static str {
    use crate::PortActionReason;
    if let Some(definition) = assessment
        .definition
        .filter(|_| assessment.reason == PortActionReason::DefinitionIneligible)
    {
        use crate::DefinitionEligibilityReason as Reason;
        return match definition.reason {
            Reason::MandatoryChecksPassed => {
                "Required catalog checks passed; review the game’s current action status."
            }
            Reason::PublisherRevoked => "The catalog publisher was revoked.",
            Reason::CuratedArtifactRevoked => {
                "This exact download was revoked. Keep your files and saves."
            }
            Reason::CuratedDistributionWithdrawn => {
                "This download was withdrawn. Permitted installed use remains available."
            }
            Reason::UnknownSafetySemantics => {
                "This version of Portcove can’t interpret the catalog’s safety requirements."
            }
            Reason::PublisherScopeRequired => "This publisher is not approved for this port.",
            Reason::EngineCapabilityRequired => {
                "This version of Portcove can’t use this setup option."
            }
            Reason::OwnershipMigrationRequired => {
                "The existing installation needs review before Portcove can manage it."
            }
            Reason::MetadataReplay => "This catalog update is older than the accepted version.",
            Reason::RefreshIncomplete => "The catalog update didn’t finish.",
            Reason::MetadataStale => "Refresh the catalog information before continuing.",
            Reason::RecordedIdentityChanged => {
                "The accepted download information changed. Review it again."
            }
            Reason::AuthenticatedIntegrityRequired => {
                "The required download verification information is missing."
            }
            Reason::LocalIntegrityFailed => "A required local file check failed.",
            Reason::MandatoryCheckFailed => {
                "A required check failed. Open the game to review the result."
            }
            Reason::SourceIdentityMismatch => {
                "The original game files don’t match the required edition."
            }
            Reason::RequiredSourceMissing => "Required original game files are missing.",
        };
    }
    match assessment.reason {
        PortActionReason::Available => {
            "This action is available; its files will be checked again before it runs."
        }
        PortActionReason::RouteNotOffered => "This setup option does not offer this action.",
        PortActionReason::AlreadyRegistered => {
            "This installation is already added to your library."
        }
        PortActionReason::UnsupportedPlatform => "This action is unavailable on this platform.",
        PortActionReason::NotInstalled => "Add or install the game before using this action.",
        PortActionReason::ReviewRequired => {
            "Review the game’s current requirements before continuing."
        }
        PortActionReason::MissingSource => "Required original game files are missing.",
        PortActionReason::UnreadableSource => {
            "Portcove can’t read the original game files at their saved location."
        }
        PortActionReason::ChangedSource => {
            "The original game files have changed since you added them. Check their saved location."
        }
        PortActionReason::IncompatibleSource => {
            "These original game files cannot be used by this version. Choose and check the required edition and format."
        }
        PortActionReason::MissingBios => "A required BIOS file is missing.",
        PortActionReason::UnreadableBios => {
            "Portcove can’t read the BIOS file at its saved location."
        }
        PortActionReason::ChangedBios => {
            "The BIOS file has changed since you added it. Check its saved location."
        }
        PortActionReason::IncompatibleBios => {
            "This BIOS edition cannot be used by this version. Choose and check a supported BIOS."
        }
        PortActionReason::MissingRuntime => "A required game component is missing.",
        PortActionReason::PreparationRequired => "Finish setting up the game files before playing.",
        PortActionReason::SharedPreferencesReviewRequired => {
            "Your Windows account or shared settings location changed. Leave the shared settings file in place. Review the game’s recovery instructions."
        }
        PortActionReason::SharedPreferencesUnavailable => {
            "Portcove can’t safely check shared settings. Leave the file unchanged, close other copies of the game and check access to your Windows profile."
        }
        PortActionReason::InvalidInstallation => {
            "Portcove couldn’t verify the installed game files."
        }
        PortActionReason::DefinitionIneligible => {
            "This game’s catalog information does not permit this action. Open the game to review the reason."
        }
        PortActionReason::MissingData => "No saved data is available for backup.",
        PortActionReason::MissingBackup => "No usable backup is available to restore.",
        PortActionReason::UnreadableData => {
            "Portcove can’t read the saved data. Check its location."
        }
        PortActionReason::UnsafeData => "The saved-data location needs a safety check.",
        PortActionReason::RecoveryRequired => {
            "An interrupted task needs recovery. Open Activity and follow its recovery instructions."
        }
        PortActionReason::AssessmentIncomplete => {
            "Portcove couldn’t finish checking this action. Refresh the game’s status."
        }
    }
}

fn memoized(input: &crate::PortRecommendationInput) -> Result<crate::PortRecommendationAssessment> {
    let id = fingerprint(input)?;
    let cache = ASSESSMENTS.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(entries) = cache.lock()
        && let Some(result) = entries.get(&id)
    {
        return Ok(result.clone());
    }
    let result = crate::assess_port_recommendations(input)?;
    if let Ok(mut entries) = cache.lock() {
        if entries.len() >= MAX_MEMOIZED_ASSESSMENTS {
            entries.pop_first();
        }
        entries.insert(id, result.clone());
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
