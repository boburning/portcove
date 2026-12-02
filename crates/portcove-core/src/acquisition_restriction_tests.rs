use super::*;
use crate::{Catalog, Platform, PortAction};
use serde_json::json;

const SHA_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const SHA_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn restriction(value: serde_json::Value) -> AcquisitionRestriction {
    serde_json::from_value(value).unwrap()
}

fn whole_download_hold() -> AcquisitionRestriction {
    restriction(json!({
        "id": "download", "effect": "hold", "operations": ["download"],
        "reason": "bundled-game-data", "explanation": "Sibling packages bundle game data."
    }))
}

fn artifact_permit(sha256: &str) -> AcquisitionRestriction {
    restriction(json!({
        "id": "reviewed", "effect": "permit", "operations": ["download"],
        "scope": {"artifacts": [{"version": "v1", "sha256": sha256}]}
    }))
}

fn known<'a>(operation: RestrictedOperation, sha256: &'a str) -> RestrictionSubject<'a> {
    RestrictionSubject::deferred(operation)
        .on(Platform::WindowsX86_64)
        .artifact(SubjectArtifact {
            version: "v1",
            sha256,
            asset_name: Some("game.zip"),
        })
}

fn listing_set(restrictions: Vec<AcquisitionRestriction>) -> EffectiveRestrictions {
    EffectiveRestrictions {
        managed: Vec::new(),
        listing: restrictions,
    }
}

#[test]
fn the_wire_shape_is_closed_and_omits_a_whole_scope() {
    let hold = whole_download_hold();
    let encoded = serde_json::to_value(&hold).unwrap();
    assert!(encoded.get("scope").is_none());
    assert_eq!(encoded["operations"], json!(["download"]));
    for invalid in [
        json!({"id":"x","effect":"hold","operations":["remove"],"reason":"bundled-game-data","explanation":"x"}),
        json!({"id":"x","effect":"hold","operations":["download"],"reason":"bundled-game-data","explanation":"x","grant":true}),
        json!({"id":"x","effect":"hold","operations":["download"],"scope":{"platforms":["windows-x86-64"],"edition":"x"},"reason":"bundled-game-data","explanation":"x"}),
        json!({"id":"x","effect":"hold","operations":["download"],"scope":{"components":[{"kind":"other","id":"x"}]},"reason":"bundled-game-data","explanation":"x"}),
        json!({"id":"x","effect":"hold","operations":["download"],"reason":"reviewed-asset-scope","explanation":"x"}),
    ] {
        assert!(serde_json::from_value::<AcquisitionRestriction>(invalid).is_err());
    }
}

#[test]
fn validation_refuses_wrong_carriers_incomplete_holds_and_ungrounded_permits() {
    let listing = RestrictionCarrier::Listing;
    let managed = RestrictionCarrier::Managed;
    validate(&[whole_download_hold(), artifact_permit(SHA_A)], listing).unwrap();
    let mut install = whole_download_hold();
    install.operations.insert(RestrictedOperation::Install);
    assert!(validate(std::slice::from_ref(&install), listing).is_err());
    validate(std::slice::from_ref(&install), managed).unwrap();
    let mut launch = whole_download_hold();
    launch.operations = BTreeSet::from([RestrictedOperation::Launch]);
    assert!(validate(std::slice::from_ref(&launch), managed).is_err());
    // Older listing readers can only see a download hold, so the listing
    // carries nothing else until they have a gate.
    assert!(validate(std::slice::from_ref(&launch), listing).is_err());
    launch.operations = BTreeSet::from([RestrictedOperation::RegisterExternal]);
    assert!(validate(std::slice::from_ref(&launch), listing).is_err());
    // A permit on an identity Core never resolves could never be proven.
    for scope in [
        json!({"inputs": ["source-profile"]}),
        json!({"components": [{"kind": "tool-artifact", "id": "tool"}]}),
    ] {
        let mut unprovable = artifact_permit(SHA_A);
        unprovable.scope = serde_json::from_value(scope.clone()).unwrap();
        assert!(validate(&[whole_download_hold(), unprovable], listing).is_err());
        let mut scoped_hold = whole_download_hold();
        scoped_hold.scope = serde_json::from_value(scope).unwrap();
        validate(&[scoped_hold], listing).unwrap();
    }

    let mut missing = whole_download_hold();
    missing.reason = None;
    assert!(validate(&[missing], listing).is_err());
    let mut missing = whole_download_hold();
    missing.explanation = Some(" padded ".into());
    assert!(validate(&[missing], listing).is_err());
    let mut explained = artifact_permit(SHA_A);
    explained.reason = Some(RestrictionReason::BundledGameData);
    assert!(validate(&[whole_download_hold(), explained], listing).is_err());
    // Data cannot grant through a permit that cancels no hold.
    assert!(validate(&[artifact_permit(SHA_A)], listing).is_err());
    let mut unrelated = artifact_permit(SHA_A);
    unrelated.operations = BTreeSet::from([RestrictedOperation::Launch]);
    assert!(validate(&[whole_download_hold(), unrelated], listing).is_err());
    let mut same_scope = artifact_permit(SHA_A);
    same_scope.scope = RestrictionScope::default();
    assert!(validate(&[whole_download_hold(), same_scope], listing).is_err());
    let duplicate = whole_download_hold();
    assert!(validate(&[whole_download_hold(), duplicate], listing).is_err());
    assert!(
        validate(
            &[whole_download_hold(), artifact_permit("not-a-digest")],
            listing
        )
        .is_err()
    );
    let mut legacy = whole_download_hold();
    legacy.reason = Some(RestrictionReason::LegacyUnclassified);
    validate(&[legacy], listing).unwrap();
}

#[test]
fn the_most_specific_decision_wins_and_a_hold_wins_a_tie() {
    let restrictions = listing_set(vec![whole_download_hold(), artifact_permit(SHA_A)]);
    let reviewed = restrictions.evaluate(&known(RestrictedOperation::Download, SHA_A));
    assert_eq!(reviewed.state, RestrictionState::Permitted);
    let sibling = restrictions.evaluate(&known(RestrictedOperation::Download, SHA_B));
    assert!(sibling.is_held());
    assert_eq!(
        sibling.explanation().as_deref(),
        Some("Sibling packages bundle game data.")
    );
    assert_eq!(sibling.reason(), Some(RestrictionReason::BundledGameData));

    let mut exact_hold = artifact_permit(SHA_A);
    exact_hold.id = "excluded".into();
    exact_hold.effect = RestrictionEffect::Hold;
    exact_hold.reason = Some(RestrictionReason::KnownDefectiveArtifact);
    exact_hold.explanation = Some("Known defective.".into());
    let tie = listing_set(vec![artifact_permit(SHA_A), exact_hold]);
    assert!(
        tie.evaluate(&known(RestrictedOperation::Download, SHA_A))
            .is_held()
    );
}

#[test]
fn a_hold_from_either_carrier_wins_over_a_permit_from_the_other() {
    let restrictions = EffectiveRestrictions {
        managed: vec![restriction(json!({
            "id": "acquisition", "effect": "hold", "operations": ["download", "install"],
            "reason": "upstream-transition-unreviewed", "explanation": "Held for review."
        }))],
        listing: vec![whole_download_hold(), artifact_permit(SHA_A)],
    };
    let outcome = restrictions.evaluate(&known(RestrictedOperation::Download, SHA_A));
    assert!(outcome.is_held());
    assert_eq!(outcome.explanation().as_deref(), Some("Held for review."));
    assert_eq!(
        outcome.decision.map(|(_, carrier)| carrier),
        Some(RestrictionCarrier::Managed)
    );
}

#[test]
fn unknown_coverage_defers_offers_and_fails_closed_on_unprovable_identities() {
    let mut exact = artifact_permit(SHA_A);
    exact.id = "excluded".into();
    exact.effect = RestrictionEffect::Hold;
    exact.operations = BTreeSet::from([RestrictedOperation::Install, RestrictedOperation::Adopt]);
    exact.reason = Some(RestrictionReason::KnownDefectiveArtifact);
    exact.explanation = Some("Known defective.".into());
    let managed = EffectiveRestrictions {
        managed: vec![exact],
        listing: Vec::new(),
    };
    let deferred = RestrictionSubject::deferred(RestrictedOperation::Install);
    assert_eq!(managed.evaluate(&deferred).state, RestrictionState::Clear);
    let adopted = RestrictionSubject::deferred(RestrictedOperation::Adopt).unverifiable_artifact();
    let outcome = managed.evaluate(&adopted);
    assert!(outcome.is_held() && outcome.unverifiable);
    assert_eq!(
        outcome.explanation().as_deref(),
        Some(UNVERIFIABLE_IDENTITY)
    );
    assert!(
        managed
            .evaluate(&known(RestrictedOperation::Install, SHA_A))
            .is_held()
    );
    assert!(
        !managed
            .evaluate(&known(RestrictedOperation::Install, SHA_B))
            .is_held()
    );

    // A possible permit keeps the offer; the decision repeats on known bytes.
    let listing = listing_set(vec![whole_download_hold(), artifact_permit(SHA_A)]);
    let offer = RestrictionSubject::deferred(RestrictedOperation::Download);
    assert_eq!(listing.evaluate(&offer).state, RestrictionState::Clear);
    // A permit never matches an identity that cannot be proven.
    let unproven =
        RestrictionSubject::deferred(RestrictedOperation::Download).unverifiable_artifact();
    assert!(listing.evaluate(&unproven).is_held());
    // Without a permit, a whole hold withholds the offer at once.
    let whole = listing_set(vec![whole_download_hold()]);
    assert!(whole.evaluate(&offer).is_held());
}

#[test]
fn removal_recovery_and_unnamed_operations_stay_available() {
    let restrictions = EffectiveRestrictions {
        managed: vec![restriction(json!({
            "id": "acquisition", "effect": "hold", "operations": ["download", "install", "update"],
            "reason": "upstream-transition-unreviewed", "explanation": "Held."
        }))],
        listing: vec![whole_download_hold()],
    };
    for action in [
        PortAction::Launch,
        PortAction::RegisterExternal,
        PortAction::RemoveManaged,
        PortAction::RemoveExternal,
        PortAction::Rollback,
        PortAction::BackupCreate,
        PortAction::BackupRestore,
    ] {
        assert!(restrictions.action_hold(action).is_none(), "{action:?}");
    }
    assert!(restrictions.action_hold(PortAction::Install).is_some());
    assert!(restrictions.action_hold(PortAction::Update).is_some());
    let launch = listing_set(vec![restriction(json!({
        "id": "launch", "effect": "hold", "operations": ["launch"],
        "reason": "upstream-prohibition", "explanation": "Launch is held."
    }))]);
    assert!(launch.action_hold(PortAction::Launch).is_some());
}

#[test]
fn operation_maps_are_total_and_never_name_removal_or_recovery() {
    use crate::DefinitionOperation as D;
    use crate::definition_repository::publisher_policy::CuratedArtifactOperation as C;
    for action in [
        PortAction::Install,
        PortAction::RegisterExternal,
        PortAction::Launch,
        PortAction::RemoveManaged,
        PortAction::RemoveExternal,
        PortAction::Rollback,
        PortAction::BackupCreate,
        PortAction::BackupRestore,
        PortAction::Update,
    ] {
        let mapped = RestrictedOperation::from_port_action(action);
        assert_eq!(
            mapped.is_some(),
            matches!(
                action,
                PortAction::Install
                    | PortAction::Update
                    | PortAction::RegisterExternal
                    | PortAction::Launch
            )
        );
    }
    for operation in [
        D::Availability,
        D::Install,
        D::RegisterExternal,
        D::Prepare,
        D::Launch,
        D::Update,
    ] {
        assert_eq!(
            RestrictedOperation::from_definition_operation(operation).is_none(),
            operation == D::Availability
        );
    }
    for operation in RestrictedOperation::ALL {
        let expected = match operation {
            RestrictedOperation::Download
            | RestrictedOperation::Install
            | RestrictedOperation::Update => Some(C::Acquisition),
            RestrictedOperation::Activate | RestrictedOperation::Launch => Some(C::LocalUse),
            _ => None,
        };
        assert_eq!(operation.curated_operation(), expected);
    }
}

#[test]
fn legacy_listing_projection_is_the_first_download_hold_at_any_scope() {
    let mut scoped = whole_download_hold();
    scoped.id = "windows".into();
    scoped.scope.platforms = vec![Platform::WindowsX86_64];
    scoped.explanation = Some("Windows packages are held.".into());
    let restrictions = [artifact_permit(SHA_A), scoped, whole_download_hold()];
    assert_eq!(
        legacy_download_projection(&restrictions),
        Some("Windows packages are held.")
    );
    assert_eq!(legacy_download_projection(&[]), None);
    let normalized = normalize_legacy_listing(Some("Legacy reason."));
    assert_eq!(
        normalized[0].reason,
        Some(RestrictionReason::LegacyUnclassified)
    );
    assert_eq!(
        legacy_download_projection(&normalized),
        Some("Legacy reason.")
    );
}

fn legacy_hold(excluded: bool) -> crate::ManagedAcquisitionHold {
    let artifact = |sha: &str| crate::ReviewedHoldArtifact {
        version: "v1".into(),
        sha256: sha.into(),
    };
    crate::ManagedAcquisitionHold {
        reason: "Held.".into(),
        activation_reason: "Not reviewed.".into(),
        reviewed_artifacts: vec![artifact(SHA_A)],
        excluded_artifacts: if excluded {
            vec![artifact(SHA_B)]
        } else {
            Vec::new()
        },
    }
}

#[test]
fn normalized_managed_holds_are_valid_and_keep_their_meaning() {
    for excluded in [false, true] {
        let restrictions = legacy_hold(excluded).to_restrictions();
        validate(&restrictions, RestrictionCarrier::Managed).unwrap();
        let set = EffectiveRestrictions {
            managed: restrictions,
            listing: Vec::new(),
        };
        let reviewed = set.evaluate(&known(RestrictedOperation::Activate, SHA_A));
        assert!(!reviewed.is_held());
        assert_eq!(
            set.evaluate(&RestrictionSubject::deferred(RestrictedOperation::Install))
                .is_held(),
            !excluded
        );
    }
}

#[test]
fn the_loader_accepts_only_changes_that_keep_or_add_restriction() {
    let baseline = vec![whole_download_hold(), artifact_permit(SHA_A)];
    validate_transition(&baseline, &baseline).unwrap();
    let mut reworded = baseline.clone();
    reworded[0].explanation = Some("Reworded.".into());
    validate_transition(&baseline, &reworded).unwrap();
    let mut added = baseline.clone();
    added.push(restriction(json!({
        "id": "launch", "effect": "hold", "operations": ["launch"],
        "reason": "upstream-prohibition", "explanation": "Launch is held."
    })));
    validate_transition(&baseline, &added).unwrap();
    validate_transition(&baseline, &baseline[..1]).unwrap();

    assert_eq!(
        validate_transition(&baseline, &[]),
        Err("a managed acquisition hold was removed")
    );
    let mut narrowed = baseline.clone();
    narrowed[0].scope.platforms = vec![Platform::WindowsX86_64];
    assert!(validate_transition(&baseline, &narrowed).is_err());
    let mut fewer = baseline.clone();
    fewer[0].operations = BTreeSet::from([RestrictedOperation::Launch]);
    assert!(validate_transition(&baseline, &fewer).is_err());
    let mut widened = baseline.clone();
    widened.push(artifact_permit(SHA_B));
    widened[2].id = "other".into();
    assert!(validate_transition(&baseline, &widened).is_err());
    let mut broader_permit = baseline.clone();
    broader_permit[1].scope = RestrictionScope {
        platforms: vec![Platform::WindowsX86_64],
        ..RestrictionScope::default()
    };
    assert!(validate_transition(&baseline, &broader_permit).is_err());
}

/// A test-only copy of the decisions Core made before typed restrictions.
mod legacy_reference {
    use crate::ManagedAcquisitionHold as Hold;

    fn matches(artifacts: &[crate::ReviewedHoldArtifact], version: &str, sha256: &str) -> bool {
        artifacts
            .iter()
            .any(|a| a.version == version && a.sha256.eq_ignore_ascii_case(sha256))
    }

    pub fn acquisition(hold: Option<&Hold>) -> Option<String> {
        hold.filter(|hold| hold.excluded_artifacts.is_empty())
            .map(|hold| hold.reason.clone())
    }

    pub fn artifact(hold: Option<&Hold>, version: &str, sha256: &str) -> Option<String> {
        hold.filter(|hold| matches(&hold.excluded_artifacts, version, sha256))
            .map(|hold| hold.reason.clone())
    }

    pub fn adoption(hold: Option<&Hold>) -> Option<String> {
        hold.filter(|hold| !hold.excluded_artifacts.is_empty())
            .map(|_| super::UNVERIFIABLE_IDENTITY.to_owned())
    }

    pub fn activation(hold: Option<&Hold>, version: &str, sha256: &str) -> Option<String> {
        let hold = hold?;
        if !matches(&hold.excluded_artifacts, version, sha256)
            && (!hold.excluded_artifacts.is_empty()
                || matches(&hold.reviewed_artifacts, version, sha256))
        {
            return None;
        }
        Some(hold.activation_reason.clone())
    }
}

#[derive(Clone, Copy, Debug)]
enum Case<'a> {
    Deferred,
    Unverifiable,
    /// A listed package without a published digest: its release is known.
    Release(&'a str),
    Known(&'a str, &'a str),
}

/// (release tag, SHA-256, asset name).
type ReviewedFile = (&'static str, &'static str, &'static str);

const OPENBGI_REVIEWED_FILES: &[ReviewedFile] = &[
    (
        "v1.0",
        "59f8292aa0cd5dd9b3e374e7297f0cc3ccdb5547862f7a061b4176078573c66c",
        "openbgi-1.0-windows-x86_64.zip",
    ),
    (
        "v1.0",
        "a3f3dd6e030374ae962487f8d867fe1bc81f76b0c4cf0ff0cff40fe408fce442",
        "openbgi-1.0-linux-x86_64.tar.gz",
    ),
];

/// Listing rows that gained a reviewed download permit for exact files after
/// the migration: (port, [(release tag, SHA-256, asset name)]). Each keeps its
/// whole-listing hold.
/// - chameleon-twist-recompiled: owner approval of the accepted v0.1 ZIP.
/// - grand-theft-auto-san-andreas-unity: lead decision under the #6134 and
///   menu-art owner exceptions for the v4.0 desktop ZIPs.
/// - linewars-ii-sdl3: lead decision under the #6090 freeware exception and
///   the bundled-fonts note for the v1.0.0 desktop archives.
/// - OpenSpideyPS1: the two game-specific ZIP streams share a repository.
/// - OpenBGI: the five playable Windows game editions share two engine-only v1.0 archives.
pub(crate) const REVIEWED_LISTING_PERMITS: &[(&str, &[ReviewedFile])] = &[
    ("arcana-alchemia-openbgi", OPENBGI_REVIEWED_FILES),
    ("haruka-ao-no-hanayome-ni-openbgi", OPENBGI_REVIEWED_FILES),
    (
        "madohi-shiroki-no-kamikakushi-openbgi",
        OPENBGI_REVIEWED_FILES,
    ),
    ("nekotsuku-sakura-openbgi", OPENBGI_REVIEWED_FILES),
    ("yumahorome-openbgi", OPENBGI_REVIEWED_FILES),
    (
        "chameleon-twist-recompiled",
        &[(
            "v0.1",
            "8e705d3826ab413afac92ea753d7f11dbc93be9ea507a3ef86bb6003019b5c56",
            "ChameleonTwistJPRecompiled.zip",
        )],
    ),
    (
        "grand-theft-auto-san-andreas-unity",
        &[
            (
                "v4.0",
                "3cf2f15827d154d172fa259117e0699fc344ab5157a1a134288820361fe27eab",
                "SanAndreasUnity-4.0-windows.zip",
            ),
            (
                "v4.0",
                "fb135b7f080517393af0b17d5c1ced9ae44951b31cfdc907eb7ed851df48859a",
                "SanAndreasUnity-4.0-linux.zip",
            ),
        ],
    ),
    (
        "linewars-ii-sdl3",
        &[
            (
                "v1.0.0",
                "5bfededd432f529ab84780c07ba1f1a970708a9c7817998a52ef0b5e844b5ef8",
                "LineWars2-SDL3-v1.0.0-win64.zip",
            ),
            (
                "v1.0.0",
                "8166787cd8a76cfa349ea35b59c3ef8b7d6624dcabe4c67097149bb9c077ac20",
                "LineWars2-SDL3-v1.0.0-linux-x86_64.tar.gz",
            ),
        ],
    ),
    (
        "openspideyps1-gtteancum-spider-man",
        &[
            (
                "sm1-v1.2",
                "a43e4e6ae4d97d49888e09981e9cf389217be171b8fdf50d855ca21f3c679c18",
                "Spider-Man-1.2-Windows-x64.zip",
            ),
            (
                "sm1-v1.1",
                "a7ed8752b40c0e36a88cca64162e71939344239f6bc7e4be6d3136f3f3fa96b7",
                "Spider-Man-1.1-Windows-x64.zip",
            ),
            (
                "sm1-v1.0",
                "790948e00cdd40a7611ef98eef14635c26a8894ee7ba504041ce8d0f3fb8ee33",
                "Spider-Man-1.0-Windows-x64.zip",
            ),
        ],
    ),
    (
        "openspideyps1-gtteancum-spider-man-2-enter-electro",
        &[
            (
                "sm2-v1.2",
                "e6ef4965abe8a377c2b114836a3762e0492a4ccc8c7bcab080343b98ccd9e9ef",
                "Spider-Man-2-1.2-Windows-x64.zip",
            ),
            (
                "sm2-v1.1",
                "3c69a7701e467b15b5b6f2fa6f0aef1abc2b478075de8e2cec0b99e97f4f700c",
                "Spider-Man-2-1.1-Windows-x64.zip",
            ),
            (
                "sm2-v1.0",
                "6de898c7e567c12716fb92848ed9eb125474b3105637eaad975fd5df0f90bf87",
                "Spider-Man-2-1.0-Windows-x64.zip",
            ),
        ],
    ),
];

/// A reviewed listing permit opens only its exact named bytes; every other
/// file, release or unresolved final identity stays held, and older readers
/// still see a hold on every download.
#[test]
fn reviewed_listing_permits_open_only_their_exact_files() {
    let catalog = Catalog::embedded().unwrap();
    for (id, files) in REVIEWED_LISTING_PERMITS {
        let listing = catalog.listing(id).unwrap();
        let [hold, permit] = listing.restrictions.as_slice() else {
            panic!("{id}: expected one hold and one permit");
        };
        assert_eq!(hold.effect, RestrictionEffect::Hold, "{id}");
        assert!(hold.scope.is_whole(), "{id}");
        assert_eq!(permit.effect, RestrictionEffect::Permit, "{id}");
        assert_eq!(
            permit.operations,
            BTreeSet::from([RestrictedOperation::Download]),
            "{id}"
        );
        assert_eq!(permit.scope.artifacts.len(), files.len(), "{id}");
        let explanation = hold.explanation.clone();
        // Older readers enforce the legacy string as a hold on every download.
        assert!(explanation.is_some(), "{id}");
        assert_eq!(
            legacy_download_projection(&listing.restrictions).map(str::to_owned),
            explanation,
            "{id}"
        );
        assert_eq!(listing.download_block_reason, explanation, "{id}");
        assert!(
            normalize_legacy_listing(listing.download_block_reason.as_deref())[0]
                .scope
                .is_whole(),
            "{id}"
        );
        let restrictions = EffectiveRestrictions::of(&catalog, id);
        let decide = |version: &str, sha256: &str, name: &str, final_phase: bool| {
            let mut subject = RestrictionSubject::deferred(RestrictedOperation::Download)
                .on(Platform::WindowsX86_64);
            subject.release = Knowledge::Known(version);
            subject = subject.artifact(SubjectArtifact {
                version,
                sha256,
                asset_name: Some(name),
            });
            if final_phase {
                subject = subject.final_check();
            }
            restrictions.evaluate(&subject).explanation()
        };
        for final_phase in [false, true] {
            for (version, sha256, name) in *files {
                assert_eq!(decide(version, sha256, name, final_phase), None, "{id}");
                assert_eq!(
                    decide(version, &sha256.to_uppercase(), name, final_phase),
                    None,
                    "{id}"
                );
                for (other_version, other_sha, other_name) in [
                    (*version, SHA_A, *name),
                    (*version, *sha256, "other.zip"),
                    ("v0.0.0-unseen", *sha256, *name),
                ] {
                    assert_eq!(
                        decide(other_version, other_sha, other_name, final_phase),
                        explanation,
                        "{id} {other_version} {other_sha} {other_name}"
                    );
                }
            }
        }
        // The final check before bytes are used defers nothing.
        let unresolved = RestrictionSubject::deferred(RestrictedOperation::Download).final_check();
        assert_eq!(
            restrictions.evaluate(&unresolved).explanation(),
            explanation,
            "{id}"
        );
    }
}

fn has_cps2_overlay_hold(listing: &crate::PortListing) -> bool {
    listing.project_url == "https://github.com/tmcleroy/cps2recomp"
        && listing
            .restrictions
            .iter()
            .any(|restriction| restriction.id == "upstream-overlay-test-builds")
}

/// The held tags themselves come from the catalog: a reviewed "hold this tag"
/// data change needs no edit here. The test proves the shape of the hold and
/// that Core holds exactly the tags it names.
#[test]
fn cps2_collection_holds_apply_only_to_the_reviewed_overlay_releases() {
    let catalog = Catalog::embedded().unwrap();
    let mut affected = 0;
    let mut collection_scope: Option<&RestrictionScope> = None;
    for listing in catalog
        .listings()
        .iter()
        .filter(|listing| listing.project_url == "https://github.com/tmcleroy/cps2recomp")
    {
        affected += 1;
        assert!(has_cps2_overlay_hold(listing), "{}", listing.id);
        let [hold] = listing.restrictions.as_slice() else {
            panic!("{}: expected one overlay hold", listing.id);
        };
        assert_eq!(hold.effect, RestrictionEffect::Hold, "{}", listing.id);
        assert_eq!(
            hold.operations,
            BTreeSet::from([RestrictedOperation::Download]),
            "{}",
            listing.id
        );
        assert_eq!(
            hold.reason,
            Some(RestrictionReason::NoUsefulRoute),
            "{}",
            listing.id
        );
        assert!(hold.tracking_issue.is_some(), "{}", listing.id);
        // Exact releases only: no platform, artifact, input or component
        // dimension widens or narrows the hold.
        let reviewed_overlays = &hold.scope.releases;
        assert!(!reviewed_overlays.is_empty(), "{}", listing.id);
        assert_eq!(
            hold.scope,
            RestrictionScope {
                releases: reviewed_overlays.clone(),
                ..RestrictionScope::default()
            },
            "{}",
            listing.id
        );
        // One upstream: every listing names the same held tags.
        match collection_scope {
            None => collection_scope = Some(&hold.scope),
            Some(first) => assert_eq!(&hold.scope, first, "{}", listing.id),
        }
        let rules = EffectiveRestrictions::of(&catalog, &listing.id);
        let offer = |tag| {
            RestrictionSubject::deferred(RestrictedOperation::Download)
                .on(Platform::WindowsX86_64)
                .artifact(SubjectArtifact {
                    version: tag,
                    sha256: SHA_A,
                    asset_name: Some("CPS2Recomp-windows-x64.zip"),
                })
        };
        for tag in reviewed_overlays {
            // Upstream names its overlay test builds `test-<date>-<platform>`
            // with an optional `-<n>` suffix; full releases are `v` versions.
            assert!(tag.starts_with("test-"), "{} {tag}", listing.id);
            let requested = offer(tag.as_str());
            assert!(rules.evaluate(&requested).is_held(), "{} {tag}", listing.id);
            assert!(
                rules.evaluate(&requested.final_check()).is_held(),
                "{} {tag}",
                listing.id
            );
        }
        // Full releases and the test builds whose text allows a fresh folder
        // stay offered. Holding one of these must change this test knowingly.
        for tag in [
            "v1.5.0",
            "v1.6.0-beta.2",
            "v1.6.0-beta.6",
            "v1.6.0-beta.7",
            "v2.0.0",
            "v2.1.0",
            "test-2026-11-18-windows",
            "test-2026-11-18-windows-2",
            "test-2026-11-23-windows",
        ] {
            let requested = offer(tag);
            assert!(
                !rules.evaluate(&requested).is_held(),
                "{} {tag}",
                listing.id
            );
            assert!(
                !rules.evaluate(&requested.final_check()).is_held(),
                "{} {tag}",
                listing.id
            );
        }
        assert_eq!(
            legacy_download_projection(&listing.restrictions),
            listing.download_block_reason.as_deref(),
            "{}",
            listing.id
        );
    }
    assert_eq!(affected, 32);
}

/// Every migrated row, platform, operation and artifact-knowledge case that a
/// Core call site can produce decides exactly as before, with the same text.
#[test]
fn migration_is_behavior_preserving() {
    use RestrictedOperation as O;
    let catalog = Catalog::embedded().unwrap();
    let managed: Vec<_> = catalog
        .ports()
        .iter()
        .filter(|port| port.managed_acquisition_hold.is_some())
        .map(|port| port.id.clone())
        .collect();
    let listed: Vec<_> = catalog
        .listings()
        .iter()
        // The later release-only CPS2 holds are checked separately above.
        .filter(|listing| {
            listing.download_block_reason.is_some() && !has_cps2_overlay_hold(listing)
        })
        .map(|listing| listing.id.clone())
        .collect();
    assert_eq!(managed.len(), 5, "managed holds");
    assert_eq!(listed.len(), 197, "listing restrictions");
    for listing in catalog.listings() {
        // Every row is typed; none relies on reader normalization.
        assert_eq!(
            listing.restrictions.is_empty(),
            listing.download_block_reason.is_none(),
            "{}",
            listing.id
        );
        assert!(
            listing
                .restrictions
                .iter()
                .all(|r| r.reason != Some(RestrictionReason::LegacyUnclassified)),
            "{}",
            listing.id
        );
    }
    let mut compared = 0_usize;
    for id in managed.iter().chain(&listed) {
        let hold = catalog
            .port(id)
            .ok()
            .and_then(|port| port.managed_acquisition_hold.as_ref());
        let listing_reason = catalog
            .listing(id)
            .ok()
            .and_then(|listing| listing.download_block_reason.clone());
        let mut cases = vec![
            Case::Deferred,
            Case::Unverifiable,
            Case::Release("v0.0.0-unseen"),
            Case::Known("v0.0.0-unseen", SHA_A),
        ];
        for artifact in hold.iter().flat_map(|hold| {
            hold.reviewed_artifacts
                .iter()
                .chain(&hold.excluded_artifacts)
        }) {
            cases.push(Case::Known(&artifact.version, &artifact.sha256));
        }
        let restrictions = EffectiveRestrictions::of(&catalog, id);
        let platforms = [
            Knowledge::Known(Platform::WindowsX86_64),
            Knowledge::Known(Platform::LinuxX86_64),
            Knowledge::Known(Platform::MacosX86_64),
            Knowledge::Known(Platform::MacosAarch64),
            Knowledge::Deferred,
        ];
        for platform in platforms {
            for operation in RestrictedOperation::ALL {
                for case in &cases {
                    let legacy = match (operation, *case) {
                        // A reviewed exact-file permit added after the migration
                        // (#8538, #1422) may still cancel the whole hold for a
                        // package whose bytes are not yet known, so the offer is
                        // not withheld. Known bytes still decide below.
                        (O::Download, Case::Deferred | Case::Release(_))
                            if REVIEWED_LISTING_PERMITS
                                .iter()
                                .any(|(permitted, _)| permitted == id) =>
                        {
                            legacy_reference::acquisition(hold)
                        }
                        (O::Download, Case::Deferred | Case::Release(_)) => {
                            legacy_reference::acquisition(hold).or(listing_reason.clone())
                        }
                        (O::Download, Case::Known(version, sha)) => {
                            legacy_reference::acquisition(hold)
                                .or(listing_reason.clone())
                                .or(legacy_reference::artifact(hold, version, sha))
                        }
                        (O::Install | O::Update, Case::Deferred | Case::Release(_)) => {
                            legacy_reference::acquisition(hold)
                        }
                        (O::Install | O::Update, Case::Known(version, sha)) => {
                            legacy_reference::acquisition(hold)
                                .or(legacy_reference::artifact(hold, version, sha))
                        }
                        (O::Adopt, Case::Unverifiable) => {
                            legacy_reference::acquisition(hold).or(legacy_reference::adoption(hold))
                        }
                        (O::Activate, Case::Known(version, sha)) => {
                            legacy_reference::activation(hold, version, sha)
                        }
                        (O::Prepare | O::RegisterExternal | O::Launch, _) => None,
                        // No Core call site evaluates these combinations.
                        _ => continue,
                    };
                    let mut subject = RestrictionSubject::deferred(operation);
                    subject.platform = platform;
                    match *case {
                        Case::Deferred => {}
                        Case::Unverifiable => subject = subject.unverifiable_artifact(),
                        Case::Release(tag) => subject.release = Knowledge::Known(tag),
                        Case::Known(version, sha256) => {
                            subject = subject.artifact(SubjectArtifact {
                                version,
                                sha256,
                                asset_name: Some("package.zip"),
                            })
                        }
                    }
                    // The phase each Core call site uses: offers and status
                    // views defer; downloaded bytes, the install artifact gate,
                    // activation and adoption are final.
                    let phases: &[bool] = match (operation, *case) {
                        (O::Activate | O::Adopt, _) => &[true],
                        (_, Case::Known(..)) => &[false, true],
                        (O::Prepare | O::RegisterExternal | O::Launch, _) => &[false, true],
                        _ => &[false],
                    };
                    for &final_phase in phases {
                        let subject = if final_phase {
                            subject.final_check()
                        } else {
                            subject
                        };
                        let typed = restrictions.evaluate(&subject).explanation();
                        assert_eq!(
                            typed, legacy,
                            "{id} {platform:?} {operation:?} {case:?} final={final_phase}"
                        );
                        compared += 1;
                    }
                }
            }
        }
        // The retained wrapper entry points agree with their previous bodies.
        assert_eq!(
            crate::managed_runtime_policy::acquisition_hold_reason(&catalog, id),
            legacy_reference::acquisition(hold),
            "{id}"
        );
        assert_eq!(
            crate::managed_runtime_policy::require_adoption_available(&catalog, id)
                .err()
                .map(|error| error.message),
            legacy_reference::adoption(hold),
            "{id}"
        );
        // The install flow runs the acquisition gate and then the final
        // artifact gate; together they decide exactly as before.
        for case in &cases {
            if let Case::Known(version, sha) = *case {
                assert_eq!(
                    crate::managed_runtime_policy::require_acquisition_available(&catalog, id)
                        .and_then(|()| {
                            crate::managed_runtime_policy::require_artifact_available(
                                &catalog, id, version, sha,
                            )
                        })
                        .err()
                        .map(|error| error.message),
                    legacy_reference::acquisition(hold)
                        .or(legacy_reference::artifact(hold, version, sha)),
                    "{id} {version}"
                );
            }
        }
    }
    assert!(compared > 157 * 5 * 8, "{compared}");
}

#[test]
fn an_unseen_identity_gains_a_scoped_permit_through_data_alone() {
    let catalog = Catalog::embedded().unwrap();
    let mut directory = catalog.listing_document().clone();
    let listing = directory
        .listings
        .iter_mut()
        .find(|listing| {
            listing.download_block_reason.is_some() && catalog.port(&listing.id).is_err()
        })
        .unwrap();
    let id = listing.id.clone();
    listing.restrictions.push(restriction(json!({
        "id": "fixture-reviewed-package", "effect": "permit", "operations": ["download"],
        "scope": {"artifacts": [{"version": "fixture-v1", "sha256": SHA_A, "asset_name": "fixture.zip"}]}
    })));
    let changed = catalog.clone().with_listing_document(directory).unwrap();
    let restrictions = EffectiveRestrictions::of(&changed, &id);
    let offer =
        RestrictionSubject::deferred(RestrictedOperation::Download).on(Platform::WindowsX86_64);
    assert!(!restrictions.evaluate(&offer).is_held());
    let bytes = |sha256| {
        RestrictionSubject::deferred(RestrictedOperation::Download).artifact(SubjectArtifact {
            version: "fixture-v1",
            sha256,
            asset_name: Some("fixture.zip"),
        })
    };
    assert_eq!(
        restrictions.evaluate(&bytes(SHA_A)).state,
        RestrictionState::Permitted
    );
    assert!(restrictions.evaluate(&bytes(SHA_B)).is_held());
    // Older readers still see the whole legacy hold.
    let legacy = changed
        .listing_document()
        .legacy_fixture()
        .export_format(14)
        .unwrap();
    let exported = legacy.listings.iter().find(|l| l.id == id).unwrap();
    assert!(exported.restrictions.is_empty());
    assert_eq!(
        exported.download_block_reason,
        catalog.listing(&id).unwrap().download_block_reason
    );
}

#[test]
fn a_format_14_reader_refuses_typed_restrictions_and_a_diverging_legacy_string() {
    let catalog = Catalog::embedded().unwrap();
    let document = catalog
        .listing_document()
        .legacy_fixture()
        .export_format(RESTRICTION_LISTING_FORMAT)
        .unwrap();
    let mut older = document.clone();
    older.format_version = 14;
    let error = older.validate().unwrap_err();
    assert!(
        error.message.contains("listing format 15"),
        "{}",
        error.message
    );
    let exported = document.export_format(14).unwrap();
    assert!(exported.listings.iter().all(|l| l.restrictions.is_empty()));
    assert_eq!(
        exported
            .listings
            .iter()
            .filter(|l| l.download_block_reason.is_some())
            .count(),
        document
            .listings
            .iter()
            .filter(|l| l.download_block_reason.is_some())
            .count()
    );
    let mut diverging = document.clone();
    let listing = diverging
        .listings
        .iter_mut()
        .find(|listing| !listing.restrictions.is_empty())
        .unwrap();
    listing.download_block_reason = Some("A weaker or different legacy text.".into());
    assert!(diverging.validate().is_err());
    let mut untyped = document;
    let listing = untyped
        .listings
        .iter_mut()
        .find(|listing| !listing.restrictions.is_empty())
        .unwrap();
    listing.restrictions.clear();
    assert!(untyped.validate().is_err());
}

#[test]
fn library_status_withholds_only_the_named_actions_with_their_reason() {
    let temporary = tempfile::tempdir().unwrap();
    let library = crate::Library::open(temporary.path().join("library")).unwrap();
    let service = crate::PortcoveService::new(library).unwrap();
    let status = service.status("open-nectar-pikmin").unwrap();
    for assessment in &status.port_actions {
        let named = matches!(assessment.action, PortAction::Install | PortAction::Update);
        assert_eq!(
            assessment.restriction,
            named.then_some(RestrictionReason::UpstreamTransitionUnreviewed),
            "{:?}",
            assessment.action
        );
        if named {
            assert_eq!(assessment.availability, crate::PortActionAvailability::Held);
            assert_eq!(assessment.reason, crate::PortActionReason::RouteNotOffered);
        }
    }
    // An exact-artifact hold leaves fresh acquisition offered until the bytes are known.
    let status = service.status("super-metroid-recomp").unwrap();
    assert!(status.port_actions.iter().all(|a| a.restriction.is_none()));
}

#[test]
fn target_inspection_reports_a_scoped_permit_as_an_offered_download() {
    let catalog = Catalog::embedded().unwrap();
    let id = catalog
        .listings()
        .iter()
        .find(|listing| {
            listing.download_block_reason.is_some() && catalog.port(&listing.id).is_err()
        })
        .unwrap()
        .id
        .clone();
    let before = crate::inspect_targets(&catalog, std::slice::from_ref(&id), &[]).unwrap();
    assert!(before.ports[0].download_restriction.is_some());
    let mut directory = catalog.listing_document().clone();
    let listing = directory.listings.iter_mut().find(|l| l.id == id).unwrap();
    listing.restrictions.push(restriction(json!({
        "id": "fixture-reviewed-package", "effect": "permit", "operations": ["download"],
        "scope": {"artifacts": [{"version": "fixture-v1", "sha256": SHA_A}]}
    })));
    let changed = catalog.clone().with_listing_document(directory).unwrap();
    let after = crate::inspect_targets(&changed, std::slice::from_ref(&id), &[]).unwrap();
    assert!(after.ports[0].download_restriction.is_none());
    for port in catalog
        .ports()
        .iter()
        .filter(|port| port.managed_acquisition_hold.is_some())
    {
        let inspected =
            crate::inspect_targets(&catalog, std::slice::from_ref(&port.id), &[]).unwrap();
        assert_eq!(
            inspected.ports[0].acquisition_hold,
            crate::managed_runtime_policy::acquisition_hold_reason(&catalog, &port.id),
        );
    }
}

#[test]
fn an_unresolvable_permit_never_opens_a_hold_at_offer_or_final() {
    let mut permit = artifact_permit(SHA_A);
    permit.scope = serde_json::from_value(json!({"inputs": ["source-profile"]})).unwrap();
    let listing = listing_set(vec![whole_download_hold(), permit]);
    let offer = RestrictionSubject::deferred(RestrictedOperation::Download);
    assert!(listing.evaluate(&offer).is_held());
    let bytes = known(RestrictedOperation::Download, SHA_B).final_check();
    assert!(listing.evaluate(&bytes).is_held());

    // A platform permit decides an offer only once the host is known, and the
    // final check never defers it.
    let mut windows = artifact_permit(SHA_A);
    windows.scope = RestrictionScope {
        platforms: vec![Platform::WindowsX86_64],
        ..RestrictionScope::default()
    };
    let listing = listing_set(vec![whole_download_hold(), windows]);
    assert!(
        listing
            .evaluate(&RestrictionSubject::deferred(RestrictedOperation::Download).final_check())
            .is_held()
    );
    assert!(
        !listing
            .evaluate(
                &RestrictionSubject::deferred(RestrictedOperation::Download)
                    .on(Platform::WindowsX86_64)
                    .final_check()
            )
            .is_held()
    );
}

#[test]
fn the_final_artifact_gate_refuses_any_hold_not_only_exact_ones() {
    let managed = EffectiveRestrictions {
        managed: vec![
            restriction(json!({
                "id": "acquisition", "effect": "hold", "operations": ["install"],
                "reason": "upstream-transition-unreviewed", "explanation": "Held."
            })),
            restriction(json!({
                "id": "reviewed", "effect": "permit", "operations": ["install"],
                "scope": {"artifacts": [{"version": "v1", "sha256": SHA_A}]}
            })),
        ],
        listing: Vec::new(),
    };
    validate(&managed.managed, RestrictionCarrier::Managed).unwrap();
    assert!(
        managed
            .artifact_hold(RestrictedOperation::Install, "v1", SHA_B)
            .is_some()
    );
    assert!(
        managed
            .artifact_hold(RestrictedOperation::Install, "v1", SHA_A)
            .is_none()
    );
    // Release selection still distinguishes an exact exclusion from a route hold.
    assert!(
        managed
            .artifact_exclusion(RestrictedOperation::Install, "v1", SHA_B)
            .is_none()
    );
}

#[test]
fn a_broader_replacement_hold_cannot_let_an_existing_permit_win() {
    let hold_install = |id: &str, scope: serde_json::Value| {
        restriction(json!({
            "id": id, "effect": "hold", "operations": ["install"], "scope": scope,
            "reason": "known-defective-artifact", "explanation": "Held."
        }))
    };
    let whole = || {
        restriction(json!({
            "id": "whole", "effect": "hold", "operations": ["install"],
            "reason": "upstream-transition-unreviewed", "explanation": "Held."
        }))
    };
    let release_permit = restriction(json!({
        "id": "release", "effect": "permit", "operations": ["install"],
        "scope": {"releases": ["v1"]}
    }));
    let baseline = vec![
        whole(),
        hold_install(
            "exact",
            json!({"artifacts": [{"version": "v1", "sha256": SHA_A}]}),
        ),
        release_permit.clone(),
    ];
    let mut swapped = whole();
    swapped.id = "exact".into();
    let candidate = vec![whole(), swapped, release_permit.clone()];
    assert!(validate_transition(&baseline, &candidate).is_err());
    validate_transition(&baseline, &baseline).unwrap();
    // A replacement that no outranking permit can reach stays acceptable.
    let mut elsewhere = release_permit;
    elsewhere.scope = RestrictionScope {
        artifacts: vec![RestrictedArtifact {
            version: "v1".into(),
            sha256: SHA_B.into(),
            asset_name: None,
        }],
        ..RestrictionScope::default()
    };
    let baseline = vec![
        whole(),
        hold_install(
            "exact",
            json!({"artifacts": [{"version": "v1", "sha256": SHA_A}]}),
        ),
        elsewhere.clone(),
    ];
    let mut swapped = whole();
    swapped.id = "exact".into();
    validate_transition(&baseline, &[whole(), swapped, elsewhere]).unwrap();
}

#[test]
fn overlapping_artifact_scopes_are_never_reported_disjoint() {
    let scope = |sha256: &str, asset_name: Option<&str>| RestrictionScope {
        artifacts: vec![RestrictedArtifact {
            version: "v1".into(),
            sha256: sha256.into(),
            asset_name: asset_name.map(Into::into),
        }],
        ..RestrictionScope::default()
    };
    let upper = SHA_A.to_ascii_uppercase();
    let overlapping = [
        (scope(&upper, None), scope(SHA_A, None)),
        (scope(SHA_A, None), scope(SHA_A, Some("game.zip"))),
        (scope(&upper, Some("game.zip")), scope(SHA_A, None)),
    ];
    for (left, right) in &overlapping {
        assert!(!left.disjoint_from(right), "{left:?} {right:?}");
        assert!(!right.disjoint_from(left), "{right:?} {left:?}");
    }
    for (left, right) in [
        (scope(SHA_A, None), scope(SHA_B, None)),
        (
            scope(SHA_A, Some("game.zip")),
            scope(SHA_A, Some("other.zip")),
        ),
    ] {
        assert!(left.disjoint_from(&right), "{left:?} {right:?}");
    }

    // Replacing the exact hold with a whole one would let the equally
    // specific permit, which lost the tie before, win for the same package.
    let whole = || {
        restriction(json!({
            "id": "whole", "effect": "hold", "operations": ["install"],
            "reason": "upstream-transition-unreviewed", "explanation": "Held."
        }))
    };
    for (held, permitted) in overlapping {
        let mut exact = whole();
        exact.id = "exact".into();
        exact.reason = Some(RestrictionReason::KnownDefectiveArtifact);
        exact.scope = held;
        let mut permit = artifact_permit(SHA_A);
        permit.operations = BTreeSet::from([RestrictedOperation::Install]);
        permit.scope = permitted;
        let baseline = vec![whole(), exact, permit.clone()];
        validate_transition(&baseline, &baseline).unwrap();
        let mut swapped = whole();
        swapped.id = "exact".into();
        assert!(validate_transition(&baseline, &[whole(), swapped, permit]).is_err());
    }
}

#[test]
fn a_fresh_adoption_refuses_any_hold_that_an_install_permit_cleared_at_offer() {
    let managed = EffectiveRestrictions {
        managed: vec![
            restriction(json!({
                "id": "acquisition", "effect": "hold",
                "operations": ["download", "install", "update", "adopt"],
                "reason": "upstream-transition-unreviewed", "explanation": "Held for review."
            })),
            restriction(json!({
                "id": "reviewed", "effect": "permit", "operations": ["install"],
                "scope": {"artifacts": [{"version": "v1", "sha256": SHA_A}]}
            })),
        ],
        listing: Vec::new(),
    };
    validate(&managed.managed, RestrictionCarrier::Managed).unwrap();
    // The offer-phase acquisition gate clears: the permit may still win.
    managed
        .require(&RestrictionSubject::deferred(RestrictedOperation::Install))
        .unwrap();
    // The recovery gate refuses only an unprovable identity, so it clears too.
    let recovery = managed.evaluate(
        &RestrictionSubject::deferred(RestrictedOperation::Adopt)
            .unverifiable_artifact()
            .final_check(),
    );
    assert!(recovery.is_held() && !recovery.unverifiable);
    let refusal = crate::managed_runtime_policy::fresh_adoption_gate(&managed).unwrap_err();
    assert_eq!(refusal.code, crate::ErrorCode::Unsupported);
    assert_eq!(refusal.message, "Held for review.");
    // Without a hold on adoption the gate stays open.
    let unheld = EffectiveRestrictions {
        managed: vec![restriction(json!({
            "id": "acquisition", "effect": "hold", "operations": ["install"],
            "reason": "upstream-transition-unreviewed", "explanation": "Held for review."
        }))],
        listing: Vec::new(),
    };
    crate::managed_runtime_policy::fresh_adoption_gate(&unheld).unwrap();
}

/// The fresh-adoption flow runs the acquisition gate, the recovery gate and
/// then the any-hold gate. For every shipped row the added gate changes no
/// decision or text, and recovery under a route-wide hold stays open.
#[test]
fn the_fresh_adoption_gate_changes_no_shipped_decision() {
    use crate::managed_runtime_policy as policy;
    let catalog = Catalog::embedded().unwrap();
    let mut route_wide = 0;
    for port in catalog.ports() {
        let id = port.id.as_str();
        let before = || {
            policy::require_acquisition_available(&catalog, id)
                .and_then(|()| policy::require_adoption_available(&catalog, id))
        };
        let after = before().and_then(|()| policy::require_fresh_adoption_available(&catalog, id));
        let before = before();
        assert_eq!(
            before.err().map(|error| error.message),
            after.err().map(|error| error.message),
            "{id}"
        );
        if port
            .managed_acquisition_hold
            .as_ref()
            .is_some_and(|hold| hold.excluded_artifacts.is_empty())
        {
            route_wide += 1;
            policy::require_adoption_available(&catalog, id).unwrap();
            assert!(policy::require_fresh_adoption_available(&catalog, id).is_err());
        }
    }
    assert!(route_wide > 0);
}

#[test]
fn download_hold_summary_reports_the_extent_that_applies_on_this_platform() {
    use DownloadHoldExtent as E;
    let windows = Some(Platform::WindowsX86_64);
    let scoped = |scope: serde_json::Value| {
        let mut hold = whole_download_hold();
        hold.scope = serde_json::from_value(scope).unwrap();
        hold.tracking_issue = Some(2913);
        hold
    };

    assert_eq!(listing_set(Vec::new()).download_hold_on(windows), None);

    let whole = listing_set(vec![whole_download_hold()])
        .download_hold_on(windows)
        .unwrap();
    assert_eq!(
        whole,
        DownloadHoldSummary {
            extent: E::Listing,
            offer_withheld: true,
            reason: RestrictionReason::BundledGameData,
            explanation: "Sibling packages bundle game data.".into(),
            tracking_issue: None,
        }
    );

    let platform = listing_set(vec![scoped(json!({"platforms": ["windows-x86-64"]}))]);
    let held = platform.download_hold_on(windows).unwrap();
    assert_eq!((held.extent, held.offer_withheld), (E::Platform, true));
    assert_eq!(held.tracking_issue, Some(2913));
    // A hold on another platform does not reach this device.
    assert_eq!(platform.download_hold_on(Some(Platform::LinuxX86_64)), None);
    assert_eq!(platform.download_hold_on(None), None);

    // Release and package holds leave the rest of the offer to its own checks.
    let releases = listing_set(vec![scoped(json!({"releases": ["0.1.0"]}))])
        .download_hold_on(windows)
        .unwrap();
    assert_eq!(
        (releases.extent, releases.offer_withheld),
        (E::Releases, false)
    );
    let packages = listing_set(vec![scoped(
        json!({"artifacts": [{"version": "v1", "sha256": SHA_A}]}),
    )])
    .download_hold_on(windows)
    .unwrap();
    assert_eq!(
        (packages.extent, packages.offer_withheld),
        (E::Packages, false)
    );
    let other_platform_release = listing_set(vec![scoped(
        json!({"platforms": ["linux-x86-64"], "releases": ["0.1.0"]}),
    )]);
    assert_eq!(other_platform_release.download_hold_on(windows), None);

    // A whole hold that an exact permit may cancel still offers reviewed files.
    let reviewed = listing_set(vec![whole_download_hold(), artifact_permit(SHA_A)])
        .download_hold_on(windows)
        .unwrap();
    assert_eq!(
        (reviewed.extent, reviewed.offer_withheld),
        (E::ReviewedPackagesOnly, false)
    );

    // A hold on an input Core cannot resolve fails closed for the whole offer.
    let input = listing_set(vec![scoped(json!({"inputs": ["source-profile"]}))])
        .download_hold_on(windows)
        .unwrap();
    assert_eq!((input.extent, input.offer_withheld), (E::Listing, true));
}

#[test]
fn download_hold_summary_matches_the_offer_gate_and_reads_both_carriers() {
    let windows = Some(Platform::WindowsX86_64);
    let managed = EffectiveRestrictions {
        managed: vec![whole_download_hold()],
        listing: Vec::new(),
    };
    let summary = managed.download_hold_on(windows).unwrap();
    assert!(summary.offer_withheld);
    // Every withheld summary agrees with the offer's own gate.
    for restrictions in [
        managed,
        listing_set(vec![whole_download_hold()]),
        listing_set(vec![whole_download_hold(), artifact_permit(SHA_B)]),
    ] {
        let subject =
            RestrictionSubject::deferred(RestrictedOperation::Download).on(Platform::WindowsX86_64);
        assert_eq!(
            restrictions
                .download_hold_on(windows)
                .is_some_and(|hold| hold.offer_withheld),
            restrictions.evaluate(&subject).is_held()
        );
    }
    // An untyped legacy string is a whole-listing hold with the reader-only code.
    let legacy = listing_set(normalize_legacy_listing(Some("Held for review.")))
        .download_hold_on(windows)
        .unwrap();
    assert_eq!(legacy.reason, RestrictionReason::LegacyUnclassified);
    assert_eq!(legacy.explanation, "Held for review.");
    let encoded = serde_json::to_value(&legacy).unwrap();
    assert_eq!(
        encoded,
        json!({"extent": "listing", "offer_withheld": true, "reason": "legacy-unclassified", "explanation": "Held for review."})
    );
}
