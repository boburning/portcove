//! Source facts shared by inspection and its consumers. These records describe
//! evidence; they do not authorize registration, installation, or filesystem work.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Platform, SourceHealth};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SourceAssessment {
    pub health: SourceHealth,
    pub classification: SourceClassification,
    pub contract: SourceContractResult,
    pub admission: SourceAdmission,
    pub evidence: Vec<SourceEvidence>,
}

impl SourceAssessment {
    pub(crate) fn known_input_failure(&self) -> bool {
        self.health == SourceHealth::Current
            && (matches!(
                self.contract,
                SourceContractResult::RecognizedNotListed { .. }
                    | SourceContractResult::KnownIncompatible { .. }
            ) || matches!(
                self.admission,
                SourceAdmission::Rejected {
                    reason: SourceRejectionReason::KnownMismatch
                        | SourceRejectionReason::AmbiguousIdentity
                        | SourceRejectionReason::CheckFailed
                }
            ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SourceClassification {
    NotEvaluated,
    Unrecognized,
    Recognized { identity: SourceIdentity },
    Ambiguous { candidates: Vec<SourceIdentity> },
}

/// Stable catalog identifiers, never display names or inferred hash-array pairs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SourceIdentity {
    pub game_id: String,
    pub variant_id: String,
    pub representation_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SourceContractResult {
    NotEvaluated,
    UnreviewedForRelease,
    Supported { contract_id: String },
    RecognizedNotListed { contract_id: String },
    KnownIncompatible { contract_id: String },
    Informational { contract_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SourceAdmission {
    NotEvaluated,
    Admitted { mode: SourceAdmissionMode },
    Rejected { reason: SourceRejectionReason },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceAdmissionMode {
    ExactIdentity,
    StructuralChecks,
    InformationalConsent,
    UpstreamValidator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceRejectionReason {
    Missing,
    Unreadable,
    Changed,
    KnownMismatch,
    AmbiguousIdentity,
    MissingTool,
    CheckFailed,
    ConsentRequired,
}

/// Missing legacy scope is explicit, not a wildcard for a newly selected variant.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SourceVariantScope {
    #[default]
    Unspecified,
    Exact {
        identity: SourceIdentity,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SourceEvidenceScope {
    pub port_id: String,
    pub platform: Platform,
    pub artifact_sha256: Option<String>,
    pub upstream_ref: Option<String>,
    pub contract_id: Option<String>,
    #[serde(default)]
    pub variant: SourceVariantScope,
    /// Version of the tested adapter/tool/check contract, not today's app build.
    pub check_version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceEvidenceKind {
    StructuralCheck,
    AutomatedLifecycle,
    HandsOn,
    KnownFailure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceEvidenceOutcome {
    Passed,
    Failed,
    NotRun,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SourceEvidence {
    pub scope: SourceEvidenceScope,
    pub kind: SourceEvidenceKind,
    pub outcome: SourceEvidenceOutcome,
    pub observed_at: i64,
    pub portcove_version: Option<String>,
    pub portcove_commit: Option<String>,
    pub method: String,
    /// Reviewed catalog evidence IDs. A renderer must not treat these as URLs.
    pub evidence_ids: Vec<String>,
    /// Exactly which managed setup steps a passed automated lifecycle check
    /// exercised. Recommendations derive setup evidence only from this list,
    /// never from `method` prose; an empty list supplies no setup evidence.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setup_coverage: Vec<SetupCoverage>,
    /// The playing dimension a failed known-failure record materially breaks,
    /// as reviewed. Recommendations treat only this field as a material
    /// regression, never `method` prose; without it the failure stays a
    /// qualification fact only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_dimension: Option<QualificationFailureDimension>,
}

/// The playing dimension a reviewed known failure materially breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QualificationFailureDimension {
    /// Content, progression, mechanics or rendering/audio correctness.
    Gameplay,
    /// Crashes, hangs or save reliability.
    Stability,
    /// A dimension this reader does not know. A reader keeps accepting a newer
    /// catalog that adds one; it never contributes a regression. A repository
    /// test keeps this catalog to known dimensions.
    #[serde(other)]
    Unrecognized,
}

/// One managed setup step a qualification check exercised on the exact artifact.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SetupCoverage {
    /// Install from the exact artifact into a managed destination.
    Install,
    /// Verify the installed files against the recorded manifest.
    Verify,
    /// A responsive native launch and ordinary close; never gameplay.
    Launch,
    /// Update from an earlier release to this one. Replacing an adopted copy
    /// with a download of the same release is not this step.
    Update,
    /// Roll back to the retained earlier release.
    Rollback,
    /// Back up and restore persistent data.
    BackupRestore,
    /// Remove and reinstall the managed installation while preserving
    /// persistent data; removing an external registration is not this step.
    RemovalPreservation,
    /// Recover from an interrupted preparation or corrupted runtime copy.
    InterruptedRecovery,
    /// A step this reader does not know. A reader keeps accepting a newer
    /// catalog that adds steps; an unknown step never contributes setup
    /// evidence, and this repository's own catalog may not use it.
    #[serde(other)]
    Unrecognized,
}

impl SourceEvidence {
    /// Exact relevance only. Callers must still inspect kind and outcome; a
    /// relevant failed check is never qualification. Historical records survive.
    pub fn applies_to(&self, scope: &SourceEvidenceScope) -> bool {
        self.scope == *scope
            && scope.artifact_sha256.as_ref().is_some_and(|hash| {
                hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
            && scope.contract_id.as_ref().is_some_and(|id| !id.is_empty())
            && scope
                .check_version
                .as_ref()
                .is_some_and(|id| !id.is_empty())
            && matches!(&scope.variant, SourceVariantScope::Exact { identity }
                if !identity.game_id.is_empty()
                    && !identity.variant_id.is_empty()
                    && !identity.representation_id.is_empty())
    }
}

#[cfg(test)]
#[path = "source_assessment_tests.rs"]
mod tests;
