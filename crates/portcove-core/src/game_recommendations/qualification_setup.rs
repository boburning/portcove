//! Setup evidence derived from Portcove's own reviewed lifecycle qualification.
//!
//! A passed `automated_lifecycle` record on the exact port, platform and
//! artifact says which managed setup steps were exercised (`setup_coverage`).
//! Only that structured list sets the rating; the record's prose never does.
//! Launch here is a responsive start and ordinary close, never gameplay.

use crate::{
    RecommendationClaim, RecommendationDimension, RecommendationEvidence,
    RecommendationEvidenceKind, RecommendationScope, SetupCoverage, SourceCatalog,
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
        .flat_map(|record| record.evidence_ids.iter())
        .find_map(|id| {
            catalog
                .evidence
                .iter()
                .find(|evidence| {
                    evidence.id == *id
                        && evidence.role == crate::CatalogEvidenceRole::PortcoveQualification
                })
                .map(|evidence| evidence.immutable_url.as_str())
                .filter(|url| url.starts_with("https://"))
        })?
        .to_owned();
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
