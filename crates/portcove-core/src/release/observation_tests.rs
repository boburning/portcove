use super::*;
use crate::release::{GithubAsset, is_beta_release};
use crate::{ArtifactRole, TargetArch, TargetOs};
use serde_json::json;

const REPOSITORY_ID: u64 = 472575717;
const CLOCK: &str = "2026-09-09T12:00:00.000Z";

fn cvlod_facts() -> Result<Value> {
    Ok(serde_json::from_str(include_str!(
        "../testdata/cvlod-upstream-metadata-2026-10-13.json"
    ))?)
}

fn inspect_cvlod(facts: Value) -> Result<UpstreamObservationReport> {
    inspect_cvlod_with_hold(facts, None)
}

fn inspect_cvlod_with_hold(
    facts: Value,
    hold: Option<crate::ManagedAcquisitionHold>,
) -> Result<UpstreamObservationReport> {
    let mut port = crate::Catalog::embedded()?.port("cvlod-recomp")?.clone();
    port.managed_acquisition_hold = hold;
    // This proposal covers Windows metadata, not other-platform qualification.
    port.platforms = vec![Platform::WindowsX86_64];
    let repository_id = facts["repository"]["id"].as_u64().unwrap();
    let document = json!({ "format": 1, "authority": "provider-observation-only",
        "port_id": port.id, "started_at": "2026-10-13T00:00:00Z",
        "completed_at": "2026-10-13T00:00:00Z", "facts_sha256": json_digest(&facts)?, "facts": facts });
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("cvlod-observation.json");
    std::fs::write(&path, serde_json::to_vec(&document)?)?;
    inspect_upstream_observation(&port, repository_id, &path)
}

#[test]
fn observation_keeps_the_excluded_candidate_distinct_from_the_reviewed_fallback() -> Result<()> {
    let facts = cvlod_facts()?;
    let artifact = |index: usize| {
        let release = &facts["releases"][index];
        let asset = release["assets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|asset| {
                asset["name"]
                    .as_str()
                    .unwrap()
                    .ends_with("-windows-x64.zip")
            })
            .unwrap();
        crate::ReviewedHoldArtifact {
            version: release["tag_name"].as_str().unwrap().into(),
            sha256: parse_digest(asset["digest"].as_str().unwrap()).unwrap(),
        }
    };
    let excluded = artifact(0);
    let reviewed = artifact(1);
    let mut hold = crate::ManagedAcquisitionHold {
        reason: "Excluded exact artifact".into(),
        activation_reason: "Excluded staged artifact".into(),
        excluded_artifacts: vec![excluded.clone()],
        reviewed_artifacts: vec![reviewed.clone()],
    };
    let report = inspect_cvlod_with_hold(facts.clone(), Some(hold.clone()))?;
    let projection = &report.projections[0];
    assert_eq!(
        projection.channel_candidate.as_ref().unwrap().tag,
        excluded.version
    );
    let selected = &projection.latest_eligible.as_ref().unwrap().release;
    assert_eq!(selected.version, reviewed.version);
    assert_eq!(selected.asset.sha256, reviewed.sha256);
    assert_eq!(projection.hold_reasons, ["reviewed-artifact-excluded"]);

    hold.reviewed_artifacts.clear();
    let report = inspect_cvlod_with_hold(facts, Some(hold))?;
    assert!(report.projections[0].latest_eligible.is_none());
    assert_eq!(
        report.projections[0].hold_reasons,
        ["reviewed-artifact-excluded", "no-reviewed-fallback"]
    );
    Ok(())
}

#[test]
fn cvlod_windows_successor_preserves_exact_versioned_selection() -> Result<()> {
    let port = crate::Catalog::embedded()?.port("cvlod-recomp")?.clone();
    let facts = cvlod_facts()?;
    for release in facts["releases"].as_array().unwrap() {
        let mut assets: Vec<GithubAsset> = serde_json::from_value(release["assets"].clone())?;
        assert_eq!(assets.len(), 6);
        let expected = format!(
            "LodRecomp-{}-windows-x64.zip",
            release["tag_name"].as_str().unwrap()
        );
        for _ in 0..assets.len() {
            assert_eq!(
                choose_asset(&port, Platform::WindowsX86_64, &assets)?.name,
                expected
            );
            assets.rotate_left(1);
        }
        assets.reverse();
        assert_eq!(
            choose_asset(&port, Platform::WindowsX86_64, &assets)?.name,
            expected
        );
    }
    for (index, version, size, digest) in [
        (
            0,
            "v0.2.27",
            29_758_946,
            "677cea596030f2ae888904884a64e685be5215eb954431fcee01bafb7757f467",
        ),
        (
            1,
            "v0.2.26",
            29_713_287,
            "be60fefdbc4a98d1cf2ab6932e69825f39268e5ad1daab950ea7b8a19e53b40a",
        ),
    ] {
        let mut selected_facts = facts.clone();
        if index == 1 {
            selected_facts["releases"].as_array_mut().unwrap().remove(0);
        }
        let report = inspect_cvlod(selected_facts)?;
        let selected = report.projections[0].latest_eligible.as_ref().unwrap();
        assert_eq!(selected.release.version, version);
        assert_eq!(
            selected.release.asset.name,
            format!("LodRecomp-{version}-windows-x64.zip")
        );
        assert_eq!(selected.release.asset.size, size);
        assert_eq!(selected.release.asset.sha256, digest);
        assert_eq!(report.eligibility_scope, "core-release-metadata");
        assert!(!report.evidence.provider_authenticated);
        assert!(!report.evidence.artifact_bytes_verified);
        assert!(!report.evidence.catalog_admission_assessed);
    }
    Ok(())
}

#[test]
fn cvlod_windows_successor_with_ambiguous_or_unhashed_package_holds_without_older_fallback()
-> Result<()> {
    let original = cvlod_facts()?;
    for defect in ["ambiguous", "unhashed"] {
        let mut facts = original.clone();
        let assets = facts["releases"][0]["assets"].as_array_mut().unwrap();
        let windows = assets
            .iter()
            .position(|asset| asset["name"] == "LodRecomp-v0.2.27-windows-x64.zip")
            .unwrap();
        match defect {
            "ambiguous" => {
                let mut duplicate = assets[windows].clone();
                duplicate["id"] = json!(999_999_999);
                duplicate["name"] = json!("LodRecomp-v0.2.27-alternate-windows-x64.zip");
                duplicate["browser_download_url"] = json!(
                    "https://github.com/fliperama86/cvlod_recomp/releases/download/v0.2.27/LodRecomp-v0.2.27-alternate-windows-x64.zip"
                );
                assets.push(duplicate);
            }
            _ => {
                assets[windows]["digest"] = Value::Null;
            }
        }
        let report = inspect_cvlod(facts)?;
        assert_eq!(
            report.projections[0].latest_observed.as_ref().unwrap().tag,
            "v0.2.27"
        );
        assert!(report.projections[0].latest_eligible.is_none(), "{defect}");
        assert_eq!(
            report.projections[0].hold_reasons,
            [if defect == "unhashed" {
                "checksum-observation-incomplete"
            } else {
                "asset-missing-or-ambiguous"
            }],
            "{defect}"
        );
    }
    Ok(())
}

fn persona_facts() -> Result<Value> {
    Ok(serde_json::from_str(include_str!(
        "../testdata/persona-upstream-metadata-2026-10-11.json"
    ))?)
}

fn inspect_persona(facts: Value) -> Result<UpstreamObservationReport> {
    let mut port = crate::Catalog::embedded()?
        .port("revelations-persona-recompiled")?
        .clone();
    port.platforms = vec![Platform::WindowsX86_64];
    let repository_id = facts["repository"]["id"].as_u64().unwrap();
    let document = json!({ "format": 1, "authority": "provider-observation-only",
        "port_id": port.id, "started_at": "2026-10-11T05:00:00Z",
        "completed_at": "2026-10-11T05:00:00Z", "facts_sha256": json_digest(&facts)?, "facts": facts });
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("persona-observation.json");
    std::fs::write(&path, serde_json::to_vec(&document)?)?;
    inspect_upstream_observation(&port, repository_id, &path)
}

#[test]
fn cvlod_withdrawn_windows_package_moves_the_windows_stream_to_the_preceding_release() -> Result<()>
{
    // The newest release keeps only other hosts' players when its Windows
    // package is withdrawn or renamed for another host (#8555 defect 1). Its
    // complete asset list puts it outside the Windows stream.
    let original = cvlod_facts()?;
    for defect in ["withdrawn", "renamed-for-linux"] {
        let mut facts = original.clone();
        let assets = facts["releases"][0]["assets"].as_array_mut().unwrap();
        let windows = assets
            .iter()
            .position(|asset| asset["name"] == "LodRecomp-v0.2.27-windows-x64.zip")
            .unwrap();
        if defect == "withdrawn" {
            assets.remove(windows);
        } else {
            assets[windows]["name"] = json!("LodRecomp-v0.2.27-linux-x64-alternate.zip");
            assets[windows]["browser_download_url"] = json!(
                "https://github.com/fliperama86/cvlod_recomp/releases/download/v0.2.27/LodRecomp-v0.2.27-linux-x64-alternate.zip"
            );
        }
        let report = inspect_cvlod(facts)?;
        let projection = &report.projections[0];
        assert_eq!(projection.latest_observed.as_ref().unwrap().tag, "v0.2.27");
        assert_eq!(
            projection.channel_candidate.as_ref().unwrap().tag,
            "v0.2.26",
            "{defect}"
        );
        assert_eq!(
            projection
                .latest_eligible
                .as_ref()
                .unwrap()
                .release
                .asset
                .name,
            "LodRecomp-v0.2.26-windows-x64.zip",
            "{defect}"
        );
        assert!(projection.hold_reasons.is_empty(), "{defect}");
        // An installation of v0.2.27 is held instead of offered v0.2.26; see
        // `release::tests::a_newer_other_host_release_is_passed_and_reported_for_a_managed_route`
        // and `service::other_host_downgrade_tests`.
    }
    Ok(())
}

#[test]
fn a_reviewed_fallback_is_named_for_asset_selection_and_coverage_stays_complete() -> Result<()> {
    let facts = cvlod_facts()?;
    let artifact = |index: usize| {
        let release = &facts["releases"][index];
        let asset = release["assets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|asset| {
                asset["name"]
                    .as_str()
                    .unwrap()
                    .ends_with("-windows-x64.zip")
            })
            .unwrap();
        crate::ReviewedHoldArtifact {
            version: release["tag_name"].as_str().unwrap().into(),
            sha256: parse_digest(asset["digest"].as_str().unwrap()).unwrap(),
        }
    };
    let mut port = crate::Catalog::embedded()?.port("cvlod-recomp")?.clone();
    port.platforms = vec![Platform::WindowsX86_64];
    port.managed_acquisition_hold = Some(crate::ManagedAcquisitionHold {
        reason: "Excluded exact artifact".into(),
        activation_reason: "Excluded staged artifact".into(),
        excluded_artifacts: vec![artifact(0)],
        reviewed_artifacts: vec![artifact(1)],
    });
    let latest = facts["releases"][0]["id"].as_u64().unwrap();
    let fallback = facts["releases"][1]["id"].as_u64().unwrap();
    let scoped = |covered: &[u64]| -> Result<UpstreamObservationReport> {
        let mut facts = facts.clone();
        for release in facts["releases"].as_array_mut().unwrap() {
            if !covered.contains(&release["id"].as_u64().unwrap()) {
                release["assets"] = json!([]);
            }
        }
        let document = json!({ "format": 2, "authority": "provider-observation-only",
            "port_id": port.id, "started_at": "2026-10-13T00:00:00Z",
            "completed_at": "2026-10-13T00:00:00Z", "facts_sha256": json_digest(&facts)?,
            "coverage": {"kind": "channel-candidate-assets", "complete_release_headers": true,
                "asset_release_ids": covered},
            "facts": facts });
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("cvlod-observation.json");
        std::fs::write(&path, serde_json::to_vec(&document)?)?;
        inspect_upstream_observation(&port, facts["repository"]["id"].as_u64().unwrap(), &path)
    };
    // Only the excluded candidate's assets were collected: the fallback is
    // named so selection can collect it, the projection holds, and the
    // accepted observation still states complete provider coverage.
    let report = scoped(&[latest])?;
    let projection = &report.projections[0];
    assert_eq!(projection.reviewed_fallback.as_ref().unwrap().id, fallback);
    assert!(projection.latest_eligible.is_none());
    assert_eq!(
        projection.hold_reasons,
        [
            "reviewed-artifact-excluded",
            "release-asset-observation-incomplete"
        ]
    );
    assert_eq!(projection.route_holds, [RouteHold::IncompleteCoverage]);
    assert_eq!(report.fact_provenance.coverage, crate::Coverage::Complete);
    // Once the fallback's assets are collected it is eligible.
    let report = scoped(&[latest, fallback])?;
    let projection = &report.projections[0];
    assert_eq!(
        projection.latest_eligible.as_ref().unwrap().release_id,
        fallback
    );
    assert_eq!(projection.reviewed_fallback.as_ref().unwrap().id, fallback);
    assert!(projection.route_holds.is_empty());
    Ok(())
}

#[test]
fn persona_owned_input_selection_preserves_complete_versioned_inventory() -> Result<()> {
    let port = crate::Catalog::embedded()?
        .port("revelations-persona-recompiled")?
        .clone();
    let facts = persona_facts()?;
    for release in facts["releases"].as_array().unwrap() {
        let mut assets: Vec<GithubAsset> = serde_json::from_value(release["assets"].clone())?;
        assert_eq!(assets.len(), 9);
        let version = &release["tag_name"].as_str().unwrap()[1..];
        let expected = [
            (
                Platform::WindowsX86_64,
                format!("revp-{version}-windows-x86_64-owned-input.zip"),
            ),
            (
                Platform::LinuxX86_64,
                format!("revp-{version}-linux-x64.zip"),
            ),
        ];
        for _ in 0..assets.len() {
            for (platform, name) in &expected {
                assert_eq!(&choose_asset(&port, *platform, &assets)?.name, name);
            }
            assets.rotate_left(1);
        }
        assets.reverse();
        for (platform, name) in &expected {
            assert_eq!(&choose_asset(&port, *platform, &assets)?.name, name);
        }
    }
    // Each exact kit needs its own source binding; the older Linux kit stays unbound.
    let catalog = crate::Catalog::embedded()?;
    let contract = catalog
        .source_catalog()
        .unwrap()
        .contracts
        .iter()
        .find(|contract| contract.id == "revelations-persona-recompiled-game-source")
        .unwrap();
    for (version, sha256, applies) in [
        (
            "v0.1.1",
            "f4336030ba9c0e032061ad6892aa5ce9ff01c4cedcbaf3a5355428e6d728158a",
            true,
        ),
        (
            "v0.1.1",
            "b4cb5d74027689465ac4778fd5d71e7f6244f39e2a43b8fe4d7a89dd959b5f70",
            true,
        ),
        (
            "v0.1.1",
            "882a0cd1b8c5f038ebdf622665c0624be393a6eecddcbb15d75eb28eee86a588",
            false,
        ),
        (
            "v0.1.0",
            "ab777700dd784bbd2feeb528a1c95cb7ca4c0f209e7a5d25a57ce0129daa8532",
            false,
        ),
    ] {
        assert_eq!(
            contract.applies_to_release(version, sha256),
            applies,
            "{version} {sha256}"
        );
    }
    let report = inspect_persona(facts)?;
    let selected = report.projections[0].latest_eligible.as_ref().unwrap();
    assert_eq!(selected.release.version, "v0.1.1");
    assert_eq!(selected.release.asset.size, 29_260_787);
    assert_eq!(
        selected.release.asset.sha256,
        "f4336030ba9c0e032061ad6892aa5ce9ff01c4cedcbaf3a5355428e6d728158a"
    );
    assert!(!report.evidence.provider_authenticated);
    assert!(!report.evidence.artifact_bytes_verified);
    assert!(!report.evidence.catalog_admission_assessed);
    Ok(())
}

#[test]
fn persona_owned_input_selection_refuses_missing_ambiguous_or_unhashed_kit() -> Result<()> {
    let original = persona_facts()?;
    for defect in ["missing", "ambiguous", "unhashed"] {
        let mut facts = original.clone();
        let assets = facts["releases"][0]["assets"].as_array_mut().unwrap();
        let kit = assets
            .iter()
            .position(|asset| asset["name"] == "revp-0.1.1-windows-x86_64-owned-input.zip")
            .unwrap();
        match defect {
            "missing" => {
                assets.remove(kit);
            }
            "ambiguous" => {
                let mut competing = assets[kit].clone();
                competing["id"] = json!(999_999_999);
                competing["name"] = json!("revp-0.1.1-windows-x86_64-owned-input-alternate.zip");
                competing["browser_download_url"] = json!(
                    "https://github.com/NJH-1001/RevPRecompile/releases/download/v0.1.1/revp-0.1.1-windows-x86_64-owned-input-alternate.zip"
                );
                assets.push(competing);
            }
            _ => {
                assets[kit]["digest"] = Value::Null;
            }
        }
        let report = inspect_persona(facts)?;
        assert_eq!(
            report.projections[0].latest_observed.as_ref().unwrap().tag,
            "v0.1.1"
        );
        assert!(report.projections[0].latest_eligible.is_none(), "{defect}");
        assert_eq!(
            report.projections[0].hold_reasons,
            [if defect == "unhashed" {
                "checksum-observation-incomplete"
            } else {
                "asset-missing-or-ambiguous"
            }],
            "{defect}"
        );
    }
    Ok(())
}

#[test]
fn persona_owned_input_requirement_does_not_redefine_unrelated_asset_hints() -> Result<()> {
    let mut port = crate::Catalog::embedded()?
        .port("revelations-persona-recompiled")?
        .clone();
    let facts = persona_facts()?;
    let mut assets: Vec<GithubAsset> =
        serde_json::from_value(facts["releases"][0]["assets"].clone())?;
    assets.retain(|asset| !asset.name.contains("owned-input"));
    assert!(choose_asset(&port, Platform::WindowsX86_64, &assets).is_err());
    port.adapter = crate::Catalog::embedded()?.port("shipwright")?.adapter;
    assert_eq!(
        choose_asset(&port, Platform::WindowsX86_64, &assets)?.name,
        "revp-0.1.1-windows-x64.zip"
    );
    port.adapter = crate::AdapterKind::PsxRecompManaged;
    port.release
        .asset_hints
        .insert(Platform::WindowsX86_64, vec!["windows-x64".into()]);
    assert_eq!(
        choose_asset(&port, Platform::WindowsX86_64, &assets)?.name,
        "revp-0.1.1-windows-x64.zip"
    );
    Ok(())
}

fn release(id: u64, tag: &str) -> Value {
    json!({
        "id": id, "tag_name": tag, "draft": false, "prerelease": false,
        "created_at": CLOCK, "published_at": CLOCK,
        "assets": [{ "id": id * 10, "name": "game-windows.zip", "state": "uploaded",
            "size": 16, "digest": format!("sha256:{}", "a".repeat(64)),
            "created_at": CLOCK, "updated_at": CLOCK,
            "browser_download_url": format!("https://github.com/HarbourMasters/Shipwright/releases/download/{tag}/game-windows.zip")
        }]
    })
}

fn envelope(releases: Vec<Value>) -> Result<Value> {
    let facts = json!({ "repository": { "id": REPOSITORY_ID, "full_name": "HarbourMasters/Shipwright", "archived": false }, "releases": releases });
    Ok(
        json!({ "format": 1, "authority": "provider-observation-only", "port_id": "shipwright",
        "started_at": CLOCK, "completed_at": CLOCK, "facts_sha256": json_digest(&facts)?, "facts": facts }),
    )
}

fn inspect(port: &PortDefinition, document: &Value) -> Result<UpstreamObservationReport> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("observation.json");
    std::fs::write(&path, serde_json::to_vec(document)?)?;
    inspect_upstream_observation(port, REPOSITORY_ID, &path)
}

#[test]
fn checksum_observation_requests_exact_sources_and_resolves_without_authoring_changes() -> Result<()>
{
    let mut port = crate::Catalog::embedded()?.port("shipwright")?.clone();
    port.platforms = vec![Platform::WindowsX86_64];
    port.channels = vec![ReleaseChannel::Stable];
    let mut release = release(1, "v1");
    release["assets"][0]["digest"] = Value::Null;
    for (id, name) in [(11, "game-windows.zip.sha256"), (12, "checksums.txt")] {
        let mut sidecar = release["assets"][0].clone();
        sidecar["id"] = json!(id);
        sidecar["name"] = json!(name);
        sidecar["browser_download_url"] = json!(format!(
            "https://github.com/HarbourMasters/Shipwright/releases/download/v1/{name}"
        ));
        release["assets"].as_array_mut().unwrap().push(sidecar);
    }
    let mut document = envelope(vec![release])?;
    let frozen = serde_json::to_vec(&port)?;
    let held = inspect(&port, &document)?;
    assert_eq!(
        held.projections[0].hold_reasons,
        ["checksum-observation-incomplete"]
    );
    assert_eq!(held.projections[0].checksum_sources.len(), 1);
    assert_eq!(held.projections[0].checksum_sources[0].asset_id, 11);
    let text = format!("{}  game-windows.zip\n", "b".repeat(64));
    document["facts"]["checksum_sidecars"] = json!([{ "release_id":1,"asset_id":11,"text":text }]);
    document["facts_sha256"] = json_digest(&document["facts"])?.into();
    let resolved = inspect(&port, &document)?;
    assert_eq!(
        resolved.projections[0]
            .latest_eligible
            .as_ref()
            .unwrap()
            .release
            .asset
            .sha256,
        "b".repeat(64)
    );
    assert!(resolved.projections[0].hold_reasons.is_empty());
    let mut runtime = None;
    super::super::merge_checksum_entries(&text, "game-windows.zip", true, &mut runtime)?;
    assert_eq!(runtime.unwrap(), "b".repeat(64));
    assert_eq!(serde_json::to_vec(&port)?, frozen);
    document["facts"]["checksum_sidecars"][0]["text"] =
        json!(format!("{text}{} game-windows.zip\n", "c".repeat(64)));
    document["facts_sha256"] = json_digest(&document["facts"])?.into();
    assert_eq!(
        inspect(&port, &document)?.projections[0].hold_reasons,
        ["checksum-ambiguity"]
    );
    document["facts"]["checksum_sidecars"][0]["text"] =
        json!(format!("{} unrelated.zip", "b".repeat(64)));
    document["facts_sha256"] = json_digest(&document["facts"])?.into();
    assert!(
        inspect(&port, &document)?.projections[0]
            .latest_eligible
            .is_none()
    );
    document["facts"]["checksum_sidecars"][0]["asset_id"] = json!(99);
    document["facts_sha256"] = json_digest(&document["facts"])?.into();
    assert!(inspect(&port, &document).is_err());
    Ok(())
}

#[test]
fn same_release_late_linux_checksum_changes_only_its_platform_projection() -> Result<()> {
    let mut port = crate::Catalog::embedded()?.port("shipwright")?.clone();
    let windows = Platform::WindowsX86_64;
    let linux = Platform::LinuxX86_64;
    port.platforms = vec![windows, linux];
    port.channels = vec![ReleaseChannel::Stable];
    port.release
        .asset_hints
        .insert(linux, vec!["game-linux-x64".into()]);
    let mut release = release(1, "v1");
    for (id, name) in [
        (11, "game-linux-x64.tar.gz"),
        (12, "game-linux-x64.tar.gz.sha256"),
    ] {
        let mut asset = release["assets"][0].clone();
        asset["id"] = json!(id);
        asset["name"] = json!(name);
        asset["digest"] = Value::Null;
        asset["browser_download_url"] = json!(format!(
            "https://github.com/HarbourMasters/Shipwright/releases/download/v1/{name}"
        ));
        release["assets"].as_array_mut().unwrap().push(asset);
    }
    let mut document = envelope(vec![release])?;
    let pending = inspect(&port, &document)?;
    let projection = |report: &UpstreamObservationReport, platform| {
        report
            .projections
            .iter()
            .position(|entry| entry.platform == platform && entry.channel == ReleaseChannel::Stable)
            .unwrap()
    };
    let win = projection(&pending, windows);
    let lx = projection(&pending, linux);
    assert_eq!(
        pending.projections[lx].hold_reasons,
        ["checksum-observation-incomplete"]
    );
    assert_eq!(pending.projections[lx].checksum_sources[0].asset_id, 12);
    let windows_before = pending.projections[win].latest_eligible.as_ref().unwrap();

    let digest = "b".repeat(64);
    document["facts"]["checksum_sidecars"] = json!([{ "release_id":1, "asset_id":12, "text":format!("{digest}  game-linux-x64.tar.gz\n") }]);
    document["facts_sha256"] = json_digest(&document["facts"])?.into();
    let complete = inspect(&port, &document)?;
    assert_ne!(pending.facts_sha256, complete.facts_sha256);
    assert_eq!(
        pending.catalog_definition_sha256,
        complete.catalog_definition_sha256
    );
    assert!(complete.projections[lx].hold_reasons.is_empty());
    let linux_after = complete.projections[lx].latest_eligible.as_ref().unwrap();
    assert_eq!((linux_after.release_id, linux_after.asset_id), (1, 11));
    assert_eq!(linux_after.release.version, "v1");
    assert_eq!(linux_after.release.asset.sha256, digest);
    let windows_after = complete.projections[win].latest_eligible.as_ref().unwrap();
    assert_eq!(windows_before.release_id, windows_after.release_id);
    assert_eq!(windows_before.asset_id, windows_after.asset_id);
    assert_eq!(windows_before.release.asset, windows_after.release.asset);
    assert_eq!(
        serde_json::to_string(&complete)?,
        serde_json::to_string(&inspect(&port, &document)?)?
    );
    Ok(())
}

#[test]
fn observations_use_shared_game_channels_and_preserve_unverified_evidence() -> Result<()> {
    let mut port = crate::Catalog::embedded()?.port("shipwright")?.clone();
    port.platforms = vec![Platform::WindowsX86_64];
    port.channels = vec![
        ReleaseChannel::Stable,
        ReleaseChannel::Beta,
        ReleaseChannel::Rolling,
    ];
    port.release.rolling_tag = Some("devbuild".into());
    let report = inspect(
        &port,
        &envelope(vec![
            release(3, "1.1-rc5"),
            release(2, "1.0.0"),
            release(1, "devbuild"),
        ])?,
    )?;
    assert_eq!(report.projections.len(), 3);
    for (index, expected_id) in [2, 3, 1].into_iter().enumerate() {
        let projection = &report.projections[index];
        assert_eq!(projection.latest_observed.as_ref().unwrap().id, 3);
        assert!(
            !projection
                .latest_observed
                .as_ref()
                .unwrap()
                .provider_prerelease
        );
        assert_eq!(
            projection.channel_candidate.as_ref().unwrap().id,
            expected_id
        );
        let eligible = projection.latest_eligible.as_ref().unwrap();
        assert_eq!(eligible.release_id, expected_id);
        assert_eq!(eligible.asset_id, expected_id * 10);
        assert_eq!(eligible.release.asset.sha256, "a".repeat(64));
    }
    assert!(!report.evidence.provider_authenticated);
    assert!(!report.evidence.artifact_bytes_verified);
    assert!(!report.evidence.catalog_admission_assessed);
    assert_eq!(report.eligibility_scope, "core-release-metadata");
    Ok(())
}

#[test]
fn a_held_latest_release_never_makes_an_older_release_current() -> Result<()> {
    let mut port = crate::Catalog::embedded()?.port("shipwright")?.clone();
    port.platforms = vec![Platform::WindowsX86_64];
    let older = envelope(vec![release(1, "1.0.0")])?;
    assert_eq!(
        inspect(&port, &older)?.projections[0]
            .latest_eligible
            .as_ref()
            .unwrap()
            .release_id,
        1
    );
    let mut held = release(2, "2.0.0");
    held["assets"][0]["digest"] = Value::Null;
    let document = envelope(vec![held.clone(), release(1, "1.0.0")])?;
    let report = inspect(&port, &document)?;
    assert_eq!(
        report.projections[0].latest_observed.as_ref().unwrap().id,
        2
    );
    assert!(report.projections[0].latest_eligible.is_none());
    assert_eq!(
        report.projections[0].hold_reasons,
        ["authenticated-digest-requires-further-resolution"]
    );
    assert!(
        report.projections[1]
            .hold_reasons
            .contains(&"channel-not-offered".into())
    );
    let mut duplicate = held["assets"][0].clone();
    duplicate["id"] = json!(21);
    duplicate["name"] = json!("another-windows.zip");
    duplicate["browser_download_url"] = json!(
        "https://github.com/HarbourMasters/Shipwright/releases/download/2.0.0/another-windows.zip"
    );
    held["assets"].as_array_mut().unwrap().push(duplicate);
    let report = inspect(&port, &envelope(vec![held])?)?;
    assert_eq!(
        report.projections[0].hold_reasons,
        ["asset-missing-or-ambiguous"]
    );
    Ok(())
}

#[test]
fn observations_reject_changed_bytes_scope_identity_and_invalid_clocks() -> Result<()> {
    let port = crate::Catalog::embedded()?.port("shipwright")?.clone();
    let mut document = envelope(vec![release(1, "1.0.0")])?;
    document["facts"]["repository"]["archived"] = json!(true);
    assert!(
        inspect(&port, &document)
            .unwrap_err()
            .to_string()
            .contains("digest differs")
    );
    document["facts_sha256"] = json!(json_digest(&document["facts"])?);
    let archived = inspect(&port, &document)?;
    assert_eq!(archived.facts_sha256, json_digest(&document["facts"])?);
    assert!(archived.projections[0].hold_reasons.is_empty());
    assert_eq!(
        archived.projections[0]
            .latest_eligible
            .as_ref()
            .unwrap()
            .release_id,
        1
    );
    document["facts"]["releases"][0]["assets"][0]["browser_download_url"] =
        json!("https://foreign.invalid/payload.exe");
    document["facts_sha256"] = json!(json_digest(&document["facts"])?);
    assert!(inspect(&port, &document).is_err());
    let mut document = envelope(vec![release(1, "1.0.0"), release(1, "2.0.0")])?;
    assert!(
        inspect(&port, &document)
            .unwrap_err()
            .to_string()
            .contains("repeated a release")
    );
    document["completed_at"] = json!("2026-02-31T12:00:00Z");
    assert!(
        inspect(&port, &document)
            .unwrap_err()
            .to_string()
            .contains("interval")
    );
    Ok(())
}

#[test]
fn native_observer_and_runtime_share_platform_stream_selection() -> Result<()> {
    let mut port = crate::Catalog::embedded()?.port("shipwright")?.clone();
    port.adapter = AdapterKind::NativePortable;
    port.platforms = vec![Platform::WindowsX86_64];
    port.release
        .asset_hints
        .insert(Platform::WindowsX86_64, vec!["windows".into()]);
    let mut linux = release(2, "2.0.0");
    linux["assets"][0]["name"] = json!("game-linux.zip");
    linux["assets"][0]["browser_download_url"] = json!(
        "https://github.com/HarbourMasters/Shipwright/releases/download/2.0.0/game-linux.zip"
    );
    let document = envelope(vec![linux, release(1, "1.0.0")])?;
    let runtime: Vec<super::super::GithubRelease> =
        serde_json::from_value(document["facts"]["releases"].clone())?;
    let selected = crate::release::select_channel_candidate(
        &runtime,
        ReleaseChannel::Stable,
        None,
        |r| {
            !r.draft
                && super::super::native_release_applies_to_platform(
                    &port,
                    Platform::WindowsX86_64,
                    r,
                )
        },
        is_beta_release,
        |r| r.tag_name.as_str(),
    )
    .unwrap();
    assert_eq!(selected.tag_name, "1.0.0");
    let report = inspect(&port, &document)?;
    assert_eq!(
        report.projections[0].latest_observed.as_ref().unwrap().id,
        2
    );
    assert_eq!(
        report.projections[0].channel_candidate.as_ref().unwrap().id,
        1
    );
    assert_eq!(
        report.projections[0]
            .latest_eligible
            .as_ref()
            .unwrap()
            .release_id,
        1
    );

    // Covered Linux-only bytes let selection advance to the preceding header,
    // but that header's uncollected assets remain UNKNOWN, never eligible.
    let mut scoped = document.clone();
    scoped["format"] = json!(2);
    scoped["coverage"] = json!({"kind":"channel-candidate-assets", "complete_release_headers":true, "asset_release_ids":[2]});
    scoped["facts"]["releases"][1]["assets"] = json!([]);
    scoped["facts_sha256"] = json!(json_digest(&scoped["facts"])?);
    let report = inspect(&port, &scoped)?;
    assert_eq!(
        report.projections[0].channel_candidate.as_ref().unwrap().id,
        1
    );
    assert_eq!(
        report.projections[0].hold_reasons,
        ["release-asset-observation-incomplete"]
    );
    assert!(report.projections[0].latest_eligible.is_none());

    // An uncollected newest release must not be skipped in favor of known old
    // assets. Empty coverage is different from a collected empty asset list.
    scoped["coverage"]["asset_release_ids"] = json!([1]);
    scoped["facts"]["releases"][0]["assets"] = json!([]);
    scoped["facts"]["releases"][1] = release(1, "1.0.0");
    scoped["facts_sha256"] = json!(json_digest(&scoped["facts"])?);
    let report = inspect(&port, &scoped)?;
    assert_eq!(
        report.projections[0].channel_candidate.as_ref().unwrap().id,
        2
    );
    assert_eq!(
        report.projections[0].hold_reasons,
        ["release-asset-observation-incomplete"]
    );
    Ok(())
}

#[test]
fn opted_in_archive_consumers_share_the_platform_stream_policy() -> Result<()> {
    let catalog = crate::Catalog::embedded()?;
    for (id, windows_name, linux_name) in [
        (
            "mega-man-x2-snes-recomp",
            "MegaManX2SNESRecomp-windows-x64-fixture-1.zip",
            "MegaManX2SNESRecomp-linux-x64-fixture-2.zip",
        ),
        (
            "sonic-the-hedgehog-recomp",
            "SonicTheHedgehogRecomp-windows-x64-fixture-1.zip",
            "SonicTheHedgehogRecomp-linux-x64-fixture-2.zip",
        ),
        (
            "super-metroid-recomp",
            "supermetroid-fixture-1-windows-x64.zip",
            "supermetroid-fixture-2-linux-x64.zip",
        ),
    ] {
        let port = catalog.port(id)?;
        let mut document = envelope(vec![release(2, "fixture-2"), release(1, "fixture-1")])?;
        document["port_id"] = json!(id);
        document["facts"]["repository"]["full_name"] = json!(port.release.repository);
        for (index, tag, name) in [(0, "fixture-2", linux_name), (1, "fixture-1", windows_name)] {
            document["facts"]["releases"][index]["assets"][0]["name"] = json!(name);
            document["facts"]["releases"][index]["assets"][0]["browser_download_url"] =
                json!(format!(
                    "https://github.com/{}/releases/download/{tag}/{name}",
                    port.release.repository
                ));
        }
        document["facts_sha256"] = json!(json_digest(&document["facts"])?);
        let observed = inspect(port, &document)?;
        assert_eq!(
            observed.projections[0]
                .channel_candidate
                .as_ref()
                .unwrap()
                .id,
            1,
            "{id}"
        );
        assert_eq!(
            observed.projections[0]
                .latest_eligible
                .as_ref()
                .unwrap()
                .release
                .asset
                .name,
            windows_name
        );
        let releases: Vec<super::super::GithubRelease> =
            serde_json::from_value(document["facts"]["releases"].clone())?;
        assert!(!super::super::native_release_applies_to_platform(
            port,
            Platform::WindowsX86_64,
            &releases[0]
        ));
        assert!(super::super::native_release_applies_to_platform(
            port,
            Platform::WindowsX86_64,
            &releases[1]
        ));
    }
    Ok(())
}

#[test]
fn scoped_observations_keep_core_channel_selection_and_require_asset_coverage() -> Result<()> {
    let mut port = crate::Catalog::embedded()?.port("shipwright")?.clone();
    port.platforms = vec![Platform::WindowsX86_64];
    port.channels = vec![
        ReleaseChannel::Stable,
        ReleaseChannel::Beta,
        ReleaseChannel::Rolling,
    ];
    port.release.rolling_tag = Some("devbuild".into());
    let mut document = envelope(vec![
        release(3, "1.1-rc5"),
        release(2, "1.0.0"),
        release(1, "devbuild"),
    ])?;
    document["format"] = json!(2);
    document["coverage"] = json!({ "kind": "channel-candidate-assets", "complete_release_headers": true, "asset_release_ids": [] });
    for release in document["facts"]["releases"].as_array_mut().unwrap() {
        release["assets"] = json!([]);
    }
    document["facts_sha256"] = json!(json_digest(&document["facts"])?);
    let headers = inspect(&port, &document)?;
    for (projection, expected) in headers.projections.iter().zip([2, 3, 1]) {
        assert_eq!(projection.channel_candidate.as_ref().unwrap().id, expected);
        assert!(projection.latest_eligible.is_none());
        assert_eq!(
            projection.hold_reasons,
            ["release-asset-observation-incomplete"]
        );
    }
    document["facts"]["releases"][1] = release(2, "1.0.0");
    document["coverage"]["asset_release_ids"] = json!([2]);
    document["facts_sha256"] = json!(json_digest(&document["facts"])?);
    let scoped = inspect(&port, &document)?;
    assert_eq!(
        scoped.projections[0]
            .latest_eligible
            .as_ref()
            .unwrap()
            .release_id,
        2
    );
    assert!(scoped.projections[1].latest_eligible.is_none());
    assert!(scoped.projections[2].latest_eligible.is_none());
    assert_eq!(
        scoped.eligibility_scope,
        "core-release-metadata-scoped-assets"
    );
    assert!(!scoped.evidence.provider_authenticated);
    assert!(!scoped.evidence.artifact_bytes_verified);
    assert!(!scoped.evidence.catalog_admission_assessed);
    Ok(())
}

#[test]
fn managed_desktop_streams_skip_real_add_on_and_foreign_release_headers() -> Result<()> {
    let catalog = crate::Catalog::embedded()?;
    let dude = [
        "doom-3-classic-dude-doom-3-unified-development-engine",
        "doom-3-resurrection-of-evil-classic-dude-doom-3-unified-development-engine",
    ];
    let wario = ["mstan-wariowaretwistedrecomp"];
    let cases = [
        (
            &dude[..],
            Platform::WindowsX86_64,
            ReleaseChannel::Stable,
            &[
                (446416764, "baked-pbr-v1"),
                (435773723, "baked-ao-v1"),
                (443250877, "v0.9.9"),
            ][..],
            443250877,
        ),
        (
            &dude[..],
            Platform::LinuxX86_64,
            ReleaseChannel::Stable,
            &[
                (446416764, "baked-pbr-v1"),
                (435773723, "baked-ao-v1"),
                (443250877, "v0.9.9"),
            ][..],
            443250877,
        ),
        (
            &wario[..],
            Platform::WindowsX86_64,
            ReleaseChannel::Beta,
            &[
                (445709228, "android-v0.0.6-rc.1"),
                (445873873, "linux-v0.0.6-rc.1"),
                (416692479, "v0.0.2"),
            ][..],
            416692479,
        ),
    ];
    for (ids, platform, channel, headers, expected) in cases {
        let releases: Vec<super::super::GithubRelease> = serde_json::from_value(Value::Array(headers.iter().map(|(id, tag)| json!({
            "id": id, "tag_name":tag, "draft":false, "prerelease":channel == ReleaseChannel::Beta, "assets":[]
        })).collect::<Vec<_>>()))?;
        for id in ids {
            let port = catalog.port(id)?;
            let selected = crate::release::select_channel_candidate(
                &releases,
                channel,
                None,
                |release| super::super::native_release_applies_to_platform(port, platform, release),
                is_beta_release,
                |release| release.tag_name.as_str(),
            );
            assert_eq!(
                selected.and_then(|release| release.id),
                Some(expected),
                "{id}"
            );
        }
    }
    Ok(())
}

#[test]
fn reviewed_other_stream_skips_headers_but_an_unrelated_pending_tag_still_holds() -> Result<()> {
    let mut port = crate::Catalog::embedded()?.port("shipwright")?.clone();
    let platform = Platform::WindowsX86_64;
    port.platforms = vec![platform];
    port.channels = vec![ReleaseChannel::Stable];
    port.release
        .github_other_stream_tag_prefixes
        .insert(platform, vec!["baked-pbr-".into()]);
    port.release.validate_github_streams(&port.platforms)?;
    assert!(
        port.release
            .validate_github_streams(&[Platform::LinuxX86_64])
            .is_err()
    );

    let mut other_stream = release(2, "baked-pbr-v1");
    other_stream["assets"] = json!([]);
    let mut document = envelope(vec![other_stream, release(1, "1.0.0")])?;
    document["format"] = json!(2);
    document["coverage"] = json!({ "kind": "channel-candidate-assets", "complete_release_headers": true, "asset_release_ids": [1] });
    document["facts_sha256"] = json!(json_digest(&document["facts"])?);
    let releases: Vec<super::super::GithubRelease> =
        serde_json::from_value(document["facts"]["releases"].clone())?;
    assert!(!super::super::native_release_applies_to_platform(
        &port,
        platform,
        &releases[0]
    ));
    let selected = inspect(&port, &document)?;
    assert_eq!(
        selected.projections[0].latest_observed.as_ref().unwrap().id,
        2
    );
    assert_eq!(
        selected.projections[0]
            .latest_eligible
            .as_ref()
            .unwrap()
            .release_id,
        1
    );

    document["facts"]["releases"][0]["tag_name"] = json!("2.0.0");
    document["facts_sha256"] = json!(json_digest(&document["facts"])?);
    let pending = inspect(&port, &document)?;
    assert_eq!(
        pending.projections[0]
            .channel_candidate
            .as_ref()
            .unwrap()
            .id,
        2
    );
    assert!(pending.projections[0].latest_eligible.is_none());
    assert_eq!(
        pending.projections[0].hold_reasons,
        ["release-asset-observation-incomplete"]
    );
    Ok(())
}

#[test]
fn scoped_observations_refuse_ambiguous_coverage_and_unassessed_asset_payloads() -> Result<()> {
    let port = crate::Catalog::embedded()?.port("shipwright")?.clone();
    let mut document = envelope(vec![release(1, "1.0.0")])?;
    document["format"] = json!(2);
    for coverage in [
        json!(null),
        json!({ "kind": "channel-candidate-assets", "complete_release_headers": false, "asset_release_ids": [1] }),
        json!({ "kind": "channel-candidate-assets", "complete_release_headers": true, "asset_release_ids": [1, 1] }),
        json!({ "kind": "channel-candidate-assets", "complete_release_headers": true, "asset_release_ids": [2] }),
        json!({ "kind": "channel-candidate-assets", "complete_release_headers": true, "asset_release_ids": [] }),
        json!({ "kind": "channel-candidate-assets", "complete_release_headers": true, "asset_release_ids": [1], "ignore_missing": true }),
    ] {
        document["coverage"] = coverage;
        assert!(inspect(&port, &document).is_err());
    }
    document["coverage"] = json!({ "kind": "channel-candidate-assets", "complete_release_headers": true, "asset_release_ids": [1] });
    assert!(inspect(&port, &document).is_ok());
    document["format"] = json!(3);
    assert!(inspect(&port, &document).is_err());
    Ok(())
}

#[test]
fn observations_accept_exact_percent_encoded_release_components() -> Result<()> {
    let port = crate::Catalog::embedded()?.port("shipwright")?.clone();
    for (tag, name, url) in [
        (
            "1.0+test",
            "game-windows.zip",
            "https://github.com/HarbourMasters/Shipwright/releases/download/1.0%2Btest/game-windows.zip",
        ),
        (
            "1.0.0",
            "game+windows.zip",
            "https://github.com/HarbourMasters/Shipwright/releases/download/1.0.0/game%2bwindows.zip",
        ),
        (
            "branch/1.0",
            "game windows.zip",
            "https://github.com/HarbourMasters/Shipwright/releases/download/branch%2F1.0/game%20windows.zip",
        ),
    ] {
        let mut observed = release(1, tag);
        observed["assets"][0]["name"] = json!(name);
        observed["assets"][0]["browser_download_url"] = json!(url);
        let report = inspect(&port, &envelope(vec![observed])?)?;
        assert_eq!(report.facts_sha256.len(), 64);
        assert!(!report.evidence.artifact_bytes_verified);
        assert!(!report.evidence.catalog_admission_assessed);
    }
    Ok(())
}

#[test]
fn observations_refuse_encoded_scope_changes_double_decoding_and_extra_components() -> Result<()> {
    let port = crate::Catalog::embedded()?.port("shipwright")?.clone();
    for url in [
        "https://github.com/HarbourMasters%2FShipwright/releases/download/1.0.0/game-windows.zip",
        "https://github.com/HarbourMasters/Shipwright/releases%2Fdownload/1.0.0/game-windows.zip",
        "https://github.com/HarbourMasters/Other/releases/download/1.0.0/game-windows.zip",
        "https://github.com/HarbourMasters/Shipwright/releases/download/1.0.0/game%252Dwindows.zip",
        "https://github.com/HarbourMasters/Shipwright/releases/download/1.0.0/game-windows.zip/extra",
        "https://github.com/HarbourMasters/Shipwright/releases/download/1.0.0/game-windows.zip?token=fixture",
        "https://foreign.invalid/HarbourMasters/Shipwright/releases/download/1.0.0/game-windows.zip",
        "https://github.com/HarbourMasters/Shipwright/releases/download/1.0.0/game%windows.zip",
    ] {
        let mut observed = release(1, "1.0.0");
        observed["assets"][0]["browser_download_url"] = json!(url);
        assert!(inspect(&port, &envelope(vec![observed])?).is_err(), "{url}");
    }
    Ok(())
}

#[test]
fn actual_encoded_primary_release_metadata_keeps_observation_only_authority() -> Result<()> {
    let fixtures: Value = serde_json::from_str(include_str!(
        "../testdata/upstream-observer-encoded-components-2026-10-27.json"
    ))?;
    let catalog = crate::Catalog::embedded()?;
    for fixture in fixtures["cases"].as_array().unwrap() {
        let port_id = fixture["port_id"].as_str().unwrap();
        let facts = fixture["facts"].clone();
        let document = json!({ "format": 1, "authority": "provider-observation-only", "port_id": port_id,
            "started_at": "2026-10-27T07:00:00Z", "completed_at": "2026-10-27T08:00:00Z",
            "facts_sha256": json_digest(&facts)?, "facts": facts });
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("actual-observation.json");
        std::fs::write(&path, serde_json::to_vec(&document)?)?;
        let report = inspect_upstream_observation(
            catalog.port(port_id)?,
            fixture["repository_id"].as_u64().unwrap(),
            &path,
        )?;
        assert!(!report.evidence.artifact_bytes_verified);
        assert!(!report.evidence.catalog_admission_assessed);
        assert!(!report.evidence.provider_authenticated);
    }
    Ok(())
}

#[test]
fn dude_doom_3_selectors_require_the_engine_and_reject_the_quake_4_addon() -> Result<()> {
    let catalog = crate::Catalog::embedded()?;
    let assets: Vec<GithubAsset> = serde_json::from_value(json!([
        {
            "name": "dude-q4-0.9.8-win64.zip",
            "browser_download_url": "https://example.test/quake4-addon",
            "size": 1
        },
        {
            "name": "dude-0.9.8-win64.zip",
            "browser_download_url": "https://example.test/doom3-engine",
            "size": 1
        }
    ]))?;
    for id in [
        "doom-3-classic-dude-doom-3-unified-development-engine",
        "doom-3-resurrection-of-evil-classic-dude-doom-3-unified-development-engine",
    ] {
        let port = catalog.port(id)?;
        assert_eq!(
            choose_asset(port, Platform::WindowsX86_64, &assets)?.name,
            "dude-0.9.8-win64.zip"
        );
        assert!(choose_asset(port, Platform::WindowsX86_64, &assets[..1]).is_err());
    }
    Ok(())
}

#[test]
fn dk64_windows_selector_covers_both_release_name_forms() -> Result<()> {
    let catalog = crate::Catalog::embedded()?;
    let port = catalog.port("donkey-kong-64-recompiled")?;
    for expected in [
        "DK64Recompiled-Windows-Release-1-0-3.zip",
        "DK64-Recompiled-Windows-Release-1-0-1.zip",
    ] {
        let assets: Vec<_> = [
            "DK64Recompiled-Windows-DevTools-x64.zip",
            "DK64Recompiled-Windows-Release-ARM64.zip",
            "DK64Recompiled-Flatpak-X64-Release-1-0-3.zip",
            "DK64Recompiled-Linux-ARM64-Release-1-0-3.zip",
            "DK64Recompiled-Linux-X64-Release-1-0-3.zip",
            "DK64Recompiled-macOS-ARM64-Release-1-0-3.zip",
            expected,
        ]
        .into_iter()
        .map(|name| GithubAsset {
            id: None,
            name: name.into(),
            browser_download_url: format!("https://example.test/{name}"),
            size: 1,
            digest: None,
            uploader: Default::default(),
            created_at: None,
        })
        .collect();
        assert_eq!(
            choose_asset(port, Platform::WindowsX86_64, &assets)?.name,
            expected
        );
    }
    Ok(())
}

fn release_with_assets(id: u64, tag: &str, names: &[&str]) -> Value {
    let mut release = release(id, tag);
    release["assets"] = json!(
        names
            .iter()
            .enumerate()
            .map(|(index, name)| json!({
                "id": id * 10 + index as u64, "name": name, "state": "uploaded",
                "size": 16, "digest": format!("sha256:{}", "a".repeat(64)),
                "created_at": CLOCK, "updated_at": CLOCK,
                "browser_download_url": format!("https://github.com/HarbourMasters/Shipwright/releases/download/{tag}/{name}")
            }))
            .collect::<Vec<_>>()
    );
    release
}

fn generic_desktop_port() -> Result<PortDefinition> {
    let mut port = crate::Catalog::embedded()?.port("shipwright")?.clone();
    port.platforms = vec![Platform::WindowsX86_64, Platform::LinuxX86_64];
    port.release.asset_hints.clear();
    port.release.curated.clear();
    port.release.github_other_stream_tag_prefixes.clear();
    Ok(port)
}

#[test]
fn a_newest_foreign_only_release_does_not_hide_an_older_desktop_release() -> Result<()> {
    let port = generic_desktop_port()?;
    for newest in [
        &["game-3.0.apk"][..],
        &["game-3.0-android-arm64.zip", "game-3.0-ios.ipa"][..],
        &["game-3.0-portmaster.zip", "game-3.0-switch.nro"][..],
    ] {
        let document = envelope(vec![
            release_with_assets(3, "3.0.0", newest),
            release_with_assets(2, "2.0.0", &["game-windows-x64.zip"]),
        ])?;
        let report = inspect(&port, &document)?;
        let windows = &report.projections[0];
        assert_eq!(windows.platform, Platform::WindowsX86_64);
        assert_eq!(windows.latest_observed.as_ref().unwrap().id, 3);
        assert_eq!(
            windows.channel_candidate.as_ref().unwrap().id,
            2,
            "{newest:?}"
        );
        let eligible = windows.latest_eligible.as_ref().unwrap();
        assert_eq!(
            (eligible.release_id, eligible.release.asset.name.as_str()),
            (2, "game-windows-x64.zip")
        );
        let fact = windows.selected_artifact.as_ref().unwrap();
        assert_eq!(
            (fact.role, fact.os, fact.arch),
            (
                ArtifactRole::DesktopGameRuntime,
                TargetOs::Windows,
                TargetArch::X86_64
            )
        );
        // No reviewed selector matched (the test port has no asset hints):
        // generic scoring keeps today's selection and records only a
        // non-authorizing filename suggestion, without a hold.
        assert_eq!(
            fact.source,
            crate::FactSource::FilenameSuggestion { rule_version: 1 }
        );
        assert!(windows.route_holds.is_empty());

        // The Windows package is outside the Linux stream: Linux selects no
        // candidate instead of offering another host's package.
        let linux = &report.projections[3];
        assert_eq!(linux.platform, Platform::LinuxX86_64);
        assert!(linux.channel_candidate.is_none());
        assert!(linux.latest_eligible.is_none());
        assert_eq!(linux.hold_reasons, ["no-published-channel-candidate"]);

        let facts = &report.release_facts[0];
        assert!(facts.assets_complete);
        assert!(facts.artifacts.iter().all(|fact| {
            matches!(
                fact.role,
                ArtifactRole::MobilePackage | ArtifactRole::ConsoleOutput
            ) && !fact.source.authorizes()
        }));
        assert_eq!(report.fact_provenance.coverage, crate::Coverage::Complete);
        assert_eq!(report.fact_provenance.facts_sha256, report.facts_sha256);
    }
    Ok(())
}

#[test]
fn a_matching_reviewed_hint_is_a_stable_declaration() -> Result<()> {
    let mut port = generic_desktop_port()?;
    port.release
        .asset_hints
        .insert(Platform::WindowsX86_64, vec!["windows-x64".into()]);
    let document = envelope(vec![release_with_assets(
        2,
        "2.0.0",
        &["game-windows-x64.zip", "game-linux-x64.tar.gz"],
    )])?;
    let report = inspect(&port, &document)?;
    let windows = report.projections[0].selected_artifact.as_ref().unwrap();
    assert_eq!(windows.source, crate::FactSource::StableDeclaration);
    // Linux has no reviewed hint: its fact stays a filename suggestion.
    let linux = report.projections[3].selected_artifact.as_ref().unwrap();
    assert!(!linux.source.authorizes());
    Ok(())
}

#[test]
fn one_desktop_host_never_selects_another_hosts_package() -> Result<()> {
    let port = generic_desktop_port()?;
    // Only the classifier names `osx` and `win32`; the older selector's
    // conflict tokens did not, so these packages tied or crossed hosts.
    let document = envelope(vec![release_with_assets(
        2,
        "2.0.0",
        &["game-osx.zip", "game-win.zip", "game-win32-linux.tar.gz"],
    )])?;
    let report = inspect(&port, &document)?;
    let windows = report.projections[0].latest_eligible.as_ref().unwrap();
    assert_eq!(windows.release.asset.name, "game-win.zip");
    let document = envelope(vec![release_with_assets(2, "2.0.0", &["game-win32.zip"])])?;
    let report = inspect(&port, &document)?;
    let linux = &report.projections[3];
    assert!(linux.channel_candidate.is_none());
    assert!(linux.latest_eligible.is_none());
    Ok(())
}

#[test]
fn incomplete_asset_coverage_stops_the_walk_with_a_typed_hold() -> Result<()> {
    let port = generic_desktop_port()?;
    let mut document = envelope(vec![
        release_with_assets(3, "3.0.0", &["game-3.0.apk"]),
        release_with_assets(2, "2.0.0", &["game-windows-x64.zip"]),
    ])?;
    document["format"] = json!(2);
    document["coverage"] = json!({"kind":"channel-candidate-assets", "complete_release_headers":true, "asset_release_ids":[2]});
    document["facts"]["releases"][0]["assets"] = json!([]);
    document["facts_sha256"] = json!(json_digest(&document["facts"])?);
    let report = inspect(&port, &document)?;
    let windows = &report.projections[0];
    // The uncollected newest release is UNKNOWN, never "no player".
    assert_eq!(windows.channel_candidate.as_ref().unwrap().id, 3);
    assert!(windows.latest_eligible.is_none());
    assert_eq!(
        windows.hold_reasons,
        ["release-asset-observation-incomplete"]
    );
    assert_eq!(windows.route_holds, [RouteHold::IncompleteCoverage]);
    // Only the releases a projection observed carry facts; the held walk
    // never reached the older release.
    assert_eq!(report.release_facts.len(), 1);
    assert_eq!(report.release_facts[0].release_id, 3);
    assert!(!report.release_facts[0].assets_complete);
    assert!(report.release_facts[0].artifacts.is_empty());
    // A selection-scoped asset gap is a projection hold, not partial provider
    // coverage: the observation itself is accepted.
    assert_eq!(report.fact_provenance.coverage, crate::Coverage::Complete);
    Ok(())
}

#[test]
fn typed_report_fields_are_additive_to_existing_projection_fields() -> Result<()> {
    let port = generic_desktop_port()?;
    let document = envelope(vec![release_with_assets(
        2,
        "2.0.0",
        &["game-windows-x64.zip", "game-linux-x64.tar.gz"],
    )])?;
    let report = serde_json::to_value(inspect(&port, &document)?)?;
    let windows = report["projections"][0].as_object().unwrap();
    let mut keys = windows.keys().map(String::as_str).collect::<Vec<_>>();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "channel",
            "channel_candidate",
            "hold_reasons",
            "latest_eligible",
            "latest_observed",
            "platform",
            "selected_artifact"
        ]
    );
    // A held projection keeps the previous field set exactly.
    let held = report["projections"][1].as_object().unwrap();
    assert!(!held.contains_key("selected_artifact"));
    assert!(!held.contains_key("route_holds"));
    assert_eq!(
        report["fact_provenance"]["coverage"],
        json!({"kind": "complete"})
    );
    assert_eq!(report["fact_provenance"]["parser_version"], 1);
    assert_eq!(
        report["release_facts"][0]["artifacts"][1]["source"],
        json!({"kind": "filename-suggestion", "rule_version": 1})
    );
    Ok(())
}
