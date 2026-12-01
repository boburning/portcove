//! Setup evidence derived from Portcove's own reviewed lifecycle qualification.
//!
//! A passed `automated_lifecycle` record on the exact port, platform and
//! artifact says which managed setup steps were exercised (`setup_coverage`).
//! Only that structured list sets the rating; the record's prose never does.
//! Launch here is a responsive start and ordinary close, never gameplay.
//!
//! A failed `known_failure` record with a reviewed `failure_dimension` is a
//! material playing regression of that port on that platform. Like an observed
//! playing failure, it applies to every artifact and device of the port until a
//! verified gameplay correction, so a newer download alone never clears it.

use crate::{
    Platform, PortDefinition, QualificationFailureDimension, RecommendationClaim,
    RecommendationDimension, RecommendationEvidence, RecommendationEvidenceKind,
    RecommendationRegression, RecommendationScope, SetupCoverage, SourceCatalog, SourceEvidence,
    SourceEvidenceKind, SourceEvidenceOutcome,
};
use std::collections::BTreeSet;

/// The rubric level the union of exercised steps supports, if any.
/// 3: repeatable setup with limitations (install, verify, launch).
/// 4: also update and rollback.
/// 5: also backup/restore, removal preservation and interrupted recovery.
fn setup_level(coverage: &BTreeSet<SetupCoverage>) -> Option<u8> {
    use SetupCoverage as C;
    let has = |steps: &[C]| steps.iter().all(|step| coverage.contains(step));
    if !has(&[C::Install, C::Verify, C::Launch]) {
        return None;
    }
    if !has(&[C::Update, C::Rollback]) {
        return Some(3);
    }
    if !has(&[
        C::BackupRestore,
        C::RemovalPreservation,
        C::InterruptedRecovery,
    ]) {
        return Some(4);
    }
    Some(5)
}

/// One Setup observation for `scope`, or nothing when no passed lifecycle
/// record covers this exact artifact on this platform with enough steps.
pub(crate) fn qualification_setup_evidence(
    catalog: Option<&SourceCatalog>,
    scope: &RecommendationScope,
) -> Option<RecommendationEvidence> {
    let catalog = catalog?;
    let artifact = scope.artifact_id.strip_prefix("sha256:")?;
    let records = catalog
        .qualification
        .iter()
        .filter(|record| {
            record.kind == SourceEvidenceKind::AutomatedLifecycle
                && record.outcome == SourceEvidenceOutcome::Passed
                && record.scope.port_id == scope.port_id
                && record.scope.platform == scope.platform
                && record
                    .scope
                    .artifact_sha256
                    .as_deref()
                    .is_some_and(|digest| digest.eq_ignore_ascii_case(artifact))
                && !record.setup_coverage.is_empty()
        })
        .collect::<Vec<_>>();
    let coverage = records
        .iter()
        .flat_map(|record| record.setup_coverage.iter().copied())
        .collect::<BTreeSet<_>>();
    let value = setup_level(&coverage)?;
    // Provenance is the reviewed immutable public HTTPS document of the record
    // that supports the highest level on its own, so the cited run covers the
    // steps that set the rating as far as any single record can.
    let mut cited = records.clone();
    cited.sort_by_key(|record| {
        std::cmp::Reverse(setup_level(
            &record.setup_coverage.iter().copied().collect(),
        ))
    });
    let source = cited
        .iter()
        .find_map(|record| qualification_document(catalog, record))?;
    let steps = coverage
        .iter()
        .filter_map(|step| match step {
            SetupCoverage::Install => Some("install"),
            SetupCoverage::Verify => Some("checked the installed files"),
            SetupCoverage::Launch => Some("start and close"),
            SetupCoverage::Update => Some("update from an earlier release"),
            SetupCoverage::Rollback => Some("roll back"),
            SetupCoverage::BackupRestore => Some("backup and restore"),
            SetupCoverage::RemovalPreservation => Some("remove and reinstall keeping saved data"),
            SetupCoverage::InterruptedRecovery => Some("recovery from interrupted setup"),
            SetupCoverage::Unrecognized => None,
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some(RecommendationEvidence {
        id: format!("portcove-qualification:{}:{artifact}", scope.port_id),
        scope: scope.clone(),
        dimension: RecommendationDimension::Setup,
        kind: RecommendationEvidenceKind::SetupObserved,
        claim: RecommendationClaim::Rating { value },
        source,
        explanation: format!(
            "Portcove's automated check of this exact download passed: {steps}. It does not test gameplay."
        ),
        observed_at: records
            .iter()
            .map(|record| u64::try_from(record.observed_at).unwrap_or_default())
            .max()
            .unwrap_or_default(),
        supersedes: BTreeSet::new(),
    })
}

/// The reviewed immutable public HTTPS document a record cites, if any.
fn qualification_document(catalog: &SourceCatalog, record: &SourceEvidence) -> Option<String> {
    record.evidence_ids.iter().find_map(|id| {
        catalog
            .evidence
            .iter()
            .find(|evidence| {
                evidence.id == *id
                    && evidence.role == crate::CatalogEvidenceRole::PortcoveQualification
            })
            .map(|evidence| evidence.immutable_url.as_str())
            .filter(|url| url.starts_with("https://"))
            .map(str::to_owned)
    })
}

/// Material playing regressions from Portcove's reviewed known failures of
/// `port` on `platform`, scoped to the compared game edition and this device.
/// They are derived afresh on each comparison from the signed catalog and are
/// never written to retained history.
/// Nothing when the port does not offer that edition, so an off-edition
/// candidate inherits nothing, and nothing from a record without a reviewed
/// dimension or a citable document.
pub(crate) fn qualification_regressions(
    catalog: Option<&SourceCatalog>,
    port: &PortDefinition,
    game_id: &str,
    edition_id: &str,
    platform: Platform,
    environment_id: &str,
) -> Vec<RecommendationRegression> {
    let Some(catalog) = catalog else {
        return Vec::new();
    };
    let offers_edition = port
        .presentation
        .as_ref()
        .and_then(|presentation| presentation.original_game.as_ref())
        .is_some_and(|game| {
            game.id == game_id
                && game
                    .source_editions
                    .iter()
                    .any(|edition| edition.id == edition_id)
        });
    if !offers_edition || !port.platforms.contains(&platform) {
        return Vec::new();
    }
    // One regression per ID, from the latest record that yields it, so two
    // records of one failure never make it ambiguous and uncorrectable, and a
    // later reproduction is not hidden by a correction of an earlier one.
    let mut regressions = std::collections::BTreeMap::<String, RecommendationRegression>::new();
    let candidates = catalog
        .qualification
        .iter()
        .filter(|record| {
            record.kind == SourceEvidenceKind::KnownFailure
                && record.outcome == SourceEvidenceOutcome::Failed
                && record.scope.port_id == port.id
                && record.scope.platform == platform
        })
        .filter_map(|record| {
            let (dimension, broken) = match record.failure_dimension? {
                QualificationFailureDimension::Gameplay => {
                    (RecommendationDimension::Gameplay, "gameplay")
                }
                QualificationFailureDimension::Stability => {
                    (RecommendationDimension::Stability, "stability")
                }
                QualificationFailureDimension::Unrecognized => return None,
            };
            // Exact qualification records always carry the artifact and check.
            let artifact = record.scope.artifact_sha256.as_deref()?.to_ascii_lowercase();
            let check = record.scope.check_version.as_deref()?;
            let found_in = record
                .scope
                .upstream_ref
                .as_deref()
                .map_or_else(String::new, |release| format!(" of release {release}"));
            Some(RecommendationRegression {
                id: format!("portcove-known-failure:{}:{check}:{artifact}:{broken}", port.id),
                // The originally affected download is kept as provenance; the
                // regression itself covers every artifact of this port.
                affected_scope: RecommendationScope {
                    game_id: game_id.to_owned(),
                    edition_id: edition_id.to_owned(),
                    port_id: port.id.clone(),
                    release_id: format!(
                        "qualified:{}",
                        record.scope.upstream_ref.as_deref().unwrap_or("unknown")
                    ),
                    artifact_id: format!("sha256:{artifact}"),
                    platform,
                    environment_id: environment_id.to_owned(),
                    source_profile_id: port
                        .source_profile
                        .clone()
                        .unwrap_or_else(|| "no-original-files".into()),
                    route_id: super::route_id(port),
                },
                dimension: Some(dimension),
                observed_at: u64::try_from(record.observed_at).unwrap_or_default(),
                source: qualification_document(catalog, record)?,
                explanation: format!(
                    "Portcove's own check{found_in} found a {broken} problem. It stays until someone confirms in play that it is fixed; a newer download alone does not clear it."
                ),
            })
        });
    for regression in candidates {
        regressions
            .entry(regression.id.clone())
            .and_modify(|kept| {
                if regression.observed_at > kept.observed_at {
                    *kept = regression.clone();
                }
            })
            .or_insert(regression);
    }
    regressions.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use SetupCoverage as C;

    fn scope(port: &str, artifact: &str) -> RecommendationScope {
        RecommendationScope {
            game_id: "game".into(),
            edition_id: "edition".into(),
            port_id: port.into(),
            release_id: "stable:1".into(),
            artifact_id: format!("sha256:{artifact}"),
            platform: crate::Platform::WindowsX86_64,
            environment_id: "unqualified-host".into(),
            source_profile_id: "source".into(),
            route_id: "managed:route".into(),
        }
    }

    #[test]
    fn reviewed_catalog_qualification_becomes_exact_artifact_setup_evidence() {
        let catalog = crate::Catalog::embedded().unwrap();
        let source = catalog.source_catalog();
        let level = |port: &str, artifact: &str| {
            qualification_setup_evidence(source, &scope(port, artifact)).map(|evidence| {
                assert_eq!(evidence.dimension, RecommendationDimension::Setup);
                assert_eq!(evidence.kind, RecommendationEvidenceKind::SetupObserved);
                assert!(
                    evidence
                        .source
                        .starts_with("https://github.com/boburning/portcove/blob/")
                );
                assert!(evidence.explanation.contains("does not test gameplay"));
                match evidence.claim {
                    RecommendationClaim::Rating { value } => value,
                    other => panic!("unexpected claim {other:?}"),
                }
            })
        };
        // Two records on one artifact combine, but a same-release adopted
        // update and an earlier-release preparation recovery do not count.
        let yu_gi_oh = "4eed315000952dee7a751a05de4413a88777cf49609d29ab77ee3765a44d0f53";
        assert_eq!(
            level("yu-gi-oh-forbidden-memories-recompiled", yu_gi_oh),
            Some(4)
        );
        // An update from an adopted copy of the same release is not an update.
        let duke = "ece88320327ffc58ec73e084c23aca274a016e45dd3558a684d59c37f88bdbc3";
        assert_eq!(level("duke-nukem-zero-hour-recompiled", duke), Some(3));
        // Install, verify and launch only.
        let dr_mario = "ba749f48725e23636845c9a79a89e17859172ac80fa7b98bf4523d12c1f0d2cf";
        assert_eq!(level("dr-mario-64-recomp", dr_mario), Some(3));
        // Two records on one artifact combine: update and rollback reach 4,
        // and without interrupted-setup recovery it stops there.
        let persona = "f4336030ba9c0e032061ad6892aa5ce9ff01c4cedcbaf3a5355428e6d728158a";
        assert_eq!(level("revelations-persona-recompiled", persona), Some(4));
        // A record that never verified the installed files supplies nothing.
        let f_zero = "4a97edf9478501ad15d5f66403298e5c983d69558b1839017acbba5c58efe658";
        assert_eq!(level("f-zero-snes-recomp", f_zero), None);
        // A different artifact, port or platform inherits nothing.
        assert_eq!(level("dr-mario-64-recomp", &"0".repeat(64)), None);
        assert_eq!(level("revelations-persona-recompiled", dr_mario), None);
        let mut linux = scope("dr-mario-64-recomp", dr_mario);
        linux.platform = crate::Platform::LinuxX86_64;
        assert!(qualification_setup_evidence(source, &linux).is_none());
        assert!(
            qualification_setup_evidence(None, &scope("dr-mario-64-recomp", dr_mario)).is_none()
        );
    }

    #[test]
    fn reviewed_known_failures_become_material_regressions_of_every_artifact() {
        let catalog = crate::Catalog::embedded().unwrap();
        let source = catalog.source_catalog();
        let regressions = |port: &str, platform| {
            let port = catalog.port(port).unwrap();
            let game = port
                .presentation
                .as_ref()
                .and_then(|presentation| presentation.original_game.as_ref())
                .unwrap();
            let edition = &game.source_editions[0].id;
            qualification_regressions(source, port, &game.id, edition, platform, "device-a")
        };
        // A crash Portcove reproduced is a stability regression of the port on
        // this platform, cited to the reviewed document and kept as provenance.
        let dr_mario = regressions("dr-mario-64-recomp", crate::Platform::WindowsX86_64);
        assert_eq!(dr_mario.len(), 1);
        let regression = &dr_mario[0];
        assert_eq!(
            regression.dimension,
            Some(RecommendationDimension::Stability)
        );
        assert_eq!(
            regression.id,
            "portcove-known-failure:dr-mario-64-recomp:dr-mario-windows-qualification-v1:ba749f48725e23636845c9a79a89e17859172ac80fa7b98bf4523d12c1f0d2cf:stability"
        );
        assert_eq!(
            regression.affected_scope.artifact_id,
            "sha256:ba749f48725e23636845c9a79a89e17859172ac80fa7b98bf4523d12c1f0d2cf"
        );
        assert_eq!(regression.affected_scope.environment_id, "device-a");
        assert!(
            regression
                .source
                .starts_with("https://github.com/boburning/portcove/blob/")
        );
        assert!(regression.explanation.contains("newer download alone"));
        // Two reviewed game-logic failures stay two distinct regressions.
        let dkc3 = regressions("dkc3-recomp", crate::Platform::WindowsX86_64);
        assert_eq!(dkc3.len(), 2);
        assert!(
            dkc3.iter()
                .all(|regression| regression.dimension == Some(RecommendationDimension::Gameplay))
        );
        // Another platform, an edition the port does not offer, a port without
        // known failures and a missing source catalog supply nothing.
        assert!(regressions("dr-mario-64-recomp", crate::Platform::LinuxX86_64).is_empty());
        let port = catalog.port("dr-mario-64-recomp").unwrap();
        let game = &port
            .presentation
            .as_ref()
            .unwrap()
            .original_game
            .as_ref()
            .unwrap()
            .id;
        let windows = crate::Platform::WindowsX86_64;
        assert!(
            qualification_regressions(source, port, game, "another-edition", windows, "d")
                .is_empty()
        );
        assert!(
            qualification_regressions(None, port, game, &port_edition(port), windows, "d")
                .is_empty()
        );
        assert!(regressions("revelations-persona-recompiled", windows).is_empty());
        // Replay-harness timing failures on one host are not reviewed as a
        // playing failure, so they stay a qualification fact only.
        assert!(regressions("snap64-recomp", windows).is_empty());
        // Two records of one failure collapse to the latest, never an
        // ambiguous pair that no correction could clear.
        let mut doubled = source.unwrap().clone();
        let copy = doubled
            .qualification
            .iter()
            .find(|record| {
                record.scope.port_id == "dr-mario-64-recomp" && record.failure_dimension.is_some()
            })
            .unwrap()
            .clone();
        let mut later = copy.clone();
        later.observed_at += 10;
        later.method.push_str(" Reproduced again.");
        doubled.qualification.push(later);
        let collapsed = qualification_regressions(
            Some(&doubled),
            port,
            game,
            &port_edition(port),
            windows,
            "d",
        );
        assert_eq!(collapsed.len(), 1);
        assert_eq!(
            collapsed[0].observed_at,
            u64::try_from(copy.observed_at + 10).unwrap()
        );
        // Without a reviewed dimension, or with one this reader does not know,
        // the failure stays a qualification fact and is never a regression.
        for dimension in [None, Some(QualificationFailureDimension::Unrecognized)] {
            let mut changed = source.unwrap().clone();
            for record in &mut changed.qualification {
                record.failure_dimension = record.failure_dimension.and(dimension);
            }
            assert!(
                qualification_regressions(
                    Some(&changed),
                    port,
                    game,
                    &port_edition(port),
                    windows,
                    "d"
                )
                .is_empty()
            );
        }
    }

    fn port_edition(port: &PortDefinition) -> String {
        port.presentation
            .as_ref()
            .unwrap()
            .original_game
            .as_ref()
            .unwrap()
            .source_editions[0]
            .id
            .clone()
    }

    #[test]
    fn levels_follow_only_the_exercised_steps() {
        let set = |steps: &[C]| steps.iter().copied().collect::<BTreeSet<_>>();
        assert_eq!(setup_level(&set(&[C::Install, C::Verify])), None);
        assert_eq!(
            setup_level(&set(&[C::Install, C::Verify, C::Launch])),
            Some(3)
        );
        assert_eq!(
            setup_level(&set(&[C::Install, C::Verify, C::Launch, C::Update])),
            Some(3)
        );
        assert_eq!(
            setup_level(&set(&[
                C::Install,
                C::Verify,
                C::Launch,
                C::Update,
                C::Rollback
            ])),
            Some(4)
        );
        assert_eq!(
            setup_level(&set(&[
                C::Install,
                C::Verify,
                C::Launch,
                C::Update,
                C::Rollback,
                C::BackupRestore,
                C::RemovalPreservation,
                C::InterruptedRecovery,
            ])),
            Some(5)
        );
    }
}
