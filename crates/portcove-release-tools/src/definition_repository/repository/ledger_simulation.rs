//! T-LEDGER (#1422): history verification over a simulated history of
//! thousands of publications gives identical outcomes whether every listing
//! body is served or only the window plus the listing-floor ledger.
use super::*;
use crate::definition_repository::history_checkpoint::{ListingFloor, check_listings};
use crate::definition_repository::listing_floor_ledger::{Entry, Recorder, withdrawn_digest};
use portcove_listing_carrier::{COMPACT_TARGET, LEGACY_TARGET};
use serde_json::json;

const PUBLICATIONS: u64 = 3_000;

fn legacy(revision: u64, withdrawn: &[String], label: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "listing_delivery_schema": 1,
        "revision": revision,
        "withdrawn_ids": withdrawn,
        "directory": {"format_version": 11, "listings": [{"id": "row", "name": label}]},
    }))
    .unwrap()
}

/// A compact carrier of the legacy document, as compact activation requires:
/// at a shared revision both carriers decode to the same bytes.
fn compact(revision: u64, withdrawn: &[String], label: &str, level: u32) -> Vec<u8> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use flate2::write::GzEncoder;
    use std::io::Write as _;
    let decoded = legacy(revision, withdrawn, label);
    let mut gzip = GzEncoder::new(Vec::new(), flate2::Compression::new(level));
    gzip.write_all(&decoded).unwrap();
    serde_json::to_vec(&json!({
        "carrier": portcove_listing_carrier::COMPACT_CARRIER,
        "decoded_bytes": decoded.len(),
        "decoded_sha256": sha(&decoded),
        "gzip_base64": STANDARD.encode(gzip.finish().unwrap()),
    }))
    .unwrap()
}

/// One signed `official-policy` version: the listing bodies it names.
#[derive(Clone)]
struct Publication {
    version: u64,
    bodies: Vec<(&'static str, Vec<u8>)>,
}

/// Legacy only, then compact beside legacy (activation), then compact only
/// (the cutover). A listing change roughly every third publication, the rest
/// renewals; one withdrawal; compact re-encodings at an unchanged revision.
fn history() -> Vec<Publication> {
    carriers(false, 1)
}

/// The same history, except that after version 2,500 compact is withdrawn
/// and legacy alone continues (a legacy-only return).
fn legacy_return() -> Vec<Publication> {
    carriers(true, 2)
}

/// `step` spaces listing revisions; a gap leaves unused lower revisions that
/// a forged ledger entry could claim without equivocating.
fn carriers(legacy_returns: bool, step: u64) -> Vec<Publication> {
    let legacy_named = |version: u64| version <= 2_500 || legacy_returns;
    let compact_named = |version: u64| version > 1_500 && (version <= 2_500 || !legacy_returns);
    let mut publications = Vec::new();
    let mut revision = 1;
    let mut withdrawn: Vec<String> = Vec::new();
    let mut legacy_body = legacy(revision, &withdrawn, "r1");
    let mut compact_body: Option<Vec<u8>> = None;
    for version in 1..=PUBLICATIONS {
        let changed = version % 3 == 0;
        if version == 1_200 {
            withdrawn.push("withdrawn-row".into());
        }
        if changed || version == 1_200 {
            revision += step;
            let label = format!("r{revision}");
            if legacy_named(version) {
                legacy_body = legacy(revision, &withdrawn, &label);
            }
            if compact_named(version) {
                compact_body = Some(compact(revision, &withdrawn, &label, 6));
            }
        } else if version == 1_501 {
            // Compact activation beside legacy at a new shared revision.
            revision += step;
            legacy_body = legacy(revision, &withdrawn, &format!("r{revision}"));
            compact_body = Some(compact(revision, &withdrawn, &format!("r{revision}"), 6));
        } else if version % 97 == 0
            && let Some(body) = compact_body.as_mut()
        {
            // Same decoded document, different bytes: equal revision, same floor.
            *body = compact(revision, &withdrawn, &format!("r{revision}"), 9);
        }
        let mut bodies = Vec::new();
        if legacy_named(version) {
            bodies.push((LEGACY_TARGET, legacy_body.clone()));
        }
        if compact_named(version)
            && let Some(body) = &compact_body
        {
            bodies.push((COMPACT_TARGET, body.clone()));
        }
        publications.push(Publication { version, bodies });
    }
    publications
}

fn descriptor(publication: &Publication) -> Targets {
    let targets = publication
        .bodies
        .iter()
        .map(|(target, body)| {
            (
                (*target).to_owned(),
                json!({"length": body.len(), "hashes": {"sha256": sha(body)}}),
            )
        })
        .collect::<serde_json::Map<_, _>>();
    serde_json::from_value(json!({
        "_type": "targets",
        "spec_version": "1.0.0",
        "version": publication.version,
        "expires": "2030-01-01T00:00:00Z",
        "targets": targets,
    }))
    .unwrap()
}

fn tree(publications: &[Publication], served: impl Fn(&str, &[u8]) -> bool) -> PublicHistory {
    let mut files = PublicHistory::default();
    for publication in publications {
        for (target, body) in &publication.bodies {
            if served(target, body) {
                files.insert(public_target_path(target, body).unwrap(), body);
            }
        }
    }
    files
}

/// What every later check consumes. Equal summaries mean equal outcomes.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    listing_revisions: BTreeMap<u64, String>,
    legacy: Option<(ListingFloor, Vec<u8>)>,
    compact: Option<ListingFloor>,
    ledger: Vec<u8>,
}

/// `verify_history`'s traversal: metadata file names in lexical order.
fn verify(
    publications: &[Publication],
    files: &PublicHistory,
    ledger: Option<&Ledger>,
) -> Result<(Outcome, HistoricalRevisionFloors)> {
    let mut floors = HistoricalRevisionFloors {
        ledger: ledger.cloned(),
        ..Default::default()
    };
    let mut ordered = publications.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|publication| {
        format!("metadata/{}.official-policy.json", publication.version)
    });
    let current = AuthenticatedTargets::default();
    for publication in ordered {
        floors.observe(
            files,
            &current,
            "official-policy.json",
            publication.version,
            &descriptor(publication),
        )?;
    }
    floors.check_ledger_floors()?;
    let (ledger, _) = listing_floor_ledger::next(&floors.recorder, ledger)?;
    Ok((
        Outcome {
            listing_revisions: floors.listing_revisions.clone(),
            legacy: floors.legacy_listing.clone(),
            compact: floors.compact_listing.clone(),
            ledger,
        },
        floors,
    ))
}

fn listings(floors: &HistoricalRevisionFloors, proposal: &[(&str, Vec<u8>)]) -> Result<()> {
    let proposal = proposal
        .iter()
        .map(|(target, body)| ((*target).to_owned(), body.clone()))
        .collect::<Files>();
    check_listings(
        &proposal,
        floors
            .legacy_listing
            .as_ref()
            .map(|(floor, body)| (floor, body.as_slice())),
        floors.compact_listing.as_ref(),
        floors.manifest_listing.as_ref(),
    )
}

/// The minimum the verifier needs: the newest body of each listing target.
fn newest_only(publications: &[Publication]) -> BTreeSet<(String, String)> {
    let mut newest = BTreeMap::<&str, (u64, String)>::new();
    for publication in publications {
        for (target, body) in &publication.bodies {
            let revision = bundle::listing_revision(target, body).unwrap().revision;
            let slot = newest.entry(target).or_insert((0, String::new()));
            if revision > slot.0 {
                *slot = (revision, sha(body));
            }
        }
    }
    newest
        .into_iter()
        .map(|(target, (_, digest))| (target.to_owned(), digest))
        .collect()
}

/// Which bodies a simulated served tree keeps.
type Served<'a> = Box<dyn Fn(&str, &[u8]) -> bool + 'a>;

fn message<T>(result: Result<T>) -> String {
    match result {
        Ok(_) => panic!("expected a refusal"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn ledger_and_window_verify_thousands_of_publications_identically() {
    let publications = history();
    let complete = tree(&publications, |_, _| true);
    let (all, all_floors) = verify(&publications, &complete, None).unwrap();
    let backfill = Ledger::parse(&all.ledger).unwrap();
    // One entry per distinct body, every one derived from bytes.
    assert_eq!(backfill.len(), complete.len());
    assert!(backfill.len() > 1_000, "{}", backfill.len());

    let keep = newest_only(&publications);
    let window = tree(&publications, |target, body| {
        keep.contains(&(target.to_owned(), sha(body)))
    });
    assert_eq!(window.len(), 2);
    // Without the ledger a pruned body stops verification, exactly as today.
    assert!(
        message(verify(&publications, &window, None)).contains("public repository file missing")
    );
    let (pruned, pruned_floors) = verify(&publications, &window, Some(&backfill)).unwrap();
    assert_eq!(pruned, all);

    // A revision bump with every withdrawal is admitted identically in both
    // modes, whether the rules in force need the last legacy bytes beside
    // compact (before the #8619 cutover) or compact alone (after it).
    let withdrawn = vec!["withdrawn-row".to_owned()];
    let floor = all.compact.as_ref().unwrap().revision;
    let (_, last_legacy) = all.legacy.clone().unwrap();
    let next = compact(floor + 1, &withdrawn, "next", 6);
    let mut admitted = 0;
    for proposal in [
        vec![(COMPACT_TARGET, next.clone())],
        vec![(LEGACY_TARGET, last_legacy), (COMPACT_TARGET, next)],
    ] {
        let a = listings(&all_floors, &proposal).map_err(|error| error.to_string());
        assert_eq!(
            a,
            listings(&pruned_floors, &proposal).map_err(|e| e.to_string())
        );
        admitted += usize::from(a.is_ok());
    }
    assert!(admitted > 0);
    // Rollback, equal-revision replacement, a forgotten withdrawal and a
    // legacy return below the compact floor: refused identically.
    for proposal in [
        vec![(COMPACT_TARGET, compact(floor - 1, &withdrawn, "old", 6))],
        vec![(COMPACT_TARGET, compact(floor, &withdrawn, "other", 6))],
        vec![(COMPACT_TARGET, compact(floor + 1, &[], "forgot", 6))],
        vec![(LEGACY_TARGET, legacy(floor, &withdrawn, "return"))],
    ] {
        let a = message(listings(&all_floors, &proposal));
        let b = message(listings(&pruned_floors, &proposal));
        assert_eq!(a, b);
    }
    // The same proposals with the retained legacy bytes beside them.
    let (_, last_legacy) = all.legacy.clone().unwrap();
    for (revision, ids, label) in [
        (floor - 1, withdrawn.clone(), "old"),
        (floor, withdrawn.clone(), "other"),
        (floor + 1, vec![], "forgot"),
    ] {
        let proposal = vec![
            (LEGACY_TARGET, last_legacy.clone()),
            (COMPACT_TARGET, compact(revision, &ids, label, 6)),
        ];
        assert_eq!(
            message(listings(&all_floors, &proposal)),
            message(listings(&pruned_floors, &proposal))
        );
    }
}

#[test]
fn historical_equivocation_is_refused_with_or_without_its_bodies() {
    let mut publications = history();
    // An equivocating signed body: an old revision with different content.
    let target = publications[999].bodies[0].0;
    let original = bundle::listing_revision(target, &publications[999].bodies[0].1).unwrap();
    let forged = legacy(original.revision, &[], "equivocation");
    publications[1_099].bodies[0] = (target, forged.clone());
    // The honest record of every body's facts, as if each had been read.
    let mut recorder = Recorder::default();
    for publication in &publications {
        for (target, body) in &publication.bodies {
            let facts = bundle::listing_revision(target, body).unwrap();
            recorder.reference(target, &sha(body), Some(publication.version));
            recorder.facts(
                Entry {
                    policy_version: publication.version,
                    target: (*target).into(),
                    sha256: sha(body),
                    length: body.len() as u64,
                    revision: facts.revision,
                    decoded_sha256: facts.decoded_sha256,
                    withdrawn_ids_count: facts.withdrawn_ids.len() as u64,
                    withdrawn_ids_sha256: withdrawn_digest(&facts.withdrawn_ids),
                },
                true,
            );
        }
    }
    let ledger = recorder.ledger().unwrap().0;
    let keep = newest_only(&publications);
    let modes: [(&str, Served<'_>); 3] = [
        ("all bodies", Box::new(|_, _| true)),
        (
            "forgery served",
            Box::new(|_, body| body == forged.as_slice()),
        ),
        (
            "window only",
            Box::new(|target, body| keep.contains(&(target.to_owned(), sha(body)))),
        ),
    ];
    for (mode, served) in modes {
        let files = tree(&publications, served);
        let failure = message(verify(&publications, &files, Some(&ledger)));
        assert!(failure.contains("history equivocates"), "{mode}: {failure}");
    }
}

#[test]
fn falsified_or_incomplete_ledgers_fail_closed_or_cannot_lower_a_floor() {
    let publications = history();
    let complete = tree(&publications, |_, _| true);
    let (all, _) = verify(&publications, &complete, None).unwrap();
    let ledger = Ledger::parse(&all.ledger).unwrap();
    let keep = newest_only(&publications);
    let window = tree(&publications, |target, body| {
        keep.contains(&(target.to_owned(), sha(body)))
    });
    let edit = |change: &dyn Fn(&mut Vec<Entry>)| {
        let mut entries = ledger.entries().to_vec();
        change(&mut entries);
        let mut recorder = Recorder::default();
        for entry in entries {
            recorder.reference(&entry.target, &entry.sha256, Some(entry.policy_version));
            recorder.facts(entry, true);
        }
        recorder.ledger().unwrap().0
    };

    // A dropped entry: the pruned body is simply missing.
    let dropped = edit(&|entries| {
        entries.remove(10);
    });
    assert!(message(verify(&publications, &window, Some(&dropped))).contains("file missing"));
    // An entry without a signed descriptor never extends into the next ledger.
    let extra = edit(&|entries| {
        let mut entry = entries[0].clone();
        entry.sha256 = "0".repeat(64);
        entry.decoded_sha256 = "0".repeat(64);
        entries.push(entry);
    });
    assert!(message(verify(&publications, &window, Some(&extra))).contains("does not extend"),);
    // A length that differs from the signed descriptor.
    let length = edit(&|entries| entries[10].length += 1);
    assert!(
        message(verify(&publications, &window, Some(&length)))
            .contains("historical target identity/bound differs")
    );
    // A changed fact is caught while its body is still served.
    // A pruned compact entry rewritten to an older, consistent revision.
    let first_compact = ledger
        .entries()
        .iter()
        .position(|entry| entry.target == COMPACT_TARGET)
        .unwrap();
    let lowered = edit(&|entries| {
        entries[first_compact].revision = entries[0].revision;
        entries[first_compact].decoded_sha256 = entries[0].decoded_sha256.clone();
    });
    assert!(message(verify(&publications, &complete, Some(&lowered))).contains("does not extend"));
    // Once pruned, a lowered entry cannot lower any floor: the newest bodies
    // are served and set every floor.
    let (outcome, _) = verify(&publications, &window, Some(&lowered)).unwrap();
    assert_eq!(
        (&outcome.legacy, &outcome.compact),
        (&all.legacy, &all.compact)
    );
    // A pruned entry raised above the served floor fails closed.
    let raised = edit(&|entries| entries[10].revision = 1_000_000);
    assert!(
        message(verify(&publications, &window, Some(&raised)))
            .contains("newest listing body is outside the served tree")
    );
    // Pruning the newest body itself fails closed even with its entry: it is
    // also the body the latest signed policy version names.
    let without_newest = tree(&publications, |_, _| false);
    assert!(
        message(verify(&publications, &without_newest, Some(&ledger)))
            .contains("body is outside the served tree")
    );
}

/// Distinct bodies of one target, oldest first, with their facts.
fn bodies_of(publications: &[Publication], target: &str) -> Vec<(Vec<u8>, u64, String)> {
    let mut bodies: Vec<(Vec<u8>, u64, String)> = Vec::new();
    for publication in publications {
        for (named, body) in &publication.bodies {
            if *named == target && bodies.last().is_none_or(|(last, _, _)| last != body) {
                let facts = bundle::listing_revision(target, body).unwrap();
                bodies.push((body.clone(), facts.revision, facts.decoded_sha256));
            }
        }
    }
    bodies
}

/// F1: a writer without a signing key deletes the newest body of a listing
/// target that is no longer current, serves an older body still named by
/// signed metadata, and lowers the deleted body's ledger entry to that older
/// body's facts so every unsigned floor stays consistent. The body the latest
/// signed policy version names must be served, so the attack is refused; the
/// honest window that serves it still prunes everything else.
fn latest_named_body_is_required(publications: &[Publication], stale: &str, current: &str) {
    let complete = tree(publications, |_, _| true);
    let (all, _) = verify(publications, &complete, None).unwrap();
    let ledger = Ledger::parse(&all.ledger).unwrap();
    // The target that is no longer current: its last body is its latest named.
    let last = publications.last().unwrap();
    assert!(last.bodies.iter().all(|(target, _)| *target != stale));
    assert!(last.bodies.iter().any(|(target, _)| *target == current));
    let stale_bodies = bodies_of(publications, stale);
    let (newest, newest_revision, _) = stale_bodies.last().unwrap().clone();
    // Compact re-encodings share a revision; the older body has a lower one.
    let (older, older_revision, _) = stale_bodies
        .iter()
        .rev()
        .find(|(_, revision, _)| *revision < newest_revision)
        .unwrap()
        .clone();
    // A lower revision no body uses, so the forged entry cannot equivocate.
    let forged_revision = older_revision - 1;
    assert!(!all.listing_revisions.contains_key(&forged_revision));
    let current_newest = bodies_of(publications, current).pop().unwrap().0;

    // Positive: only the latest named bodies (plus an older pinned body) are
    // served; every other body is pruned and verified from the ledger.
    let honest = tree(publications, |_, body| {
        body == newest.as_slice() || body == older.as_slice() || body == current_newest.as_slice()
    });
    assert_eq!(honest.len(), 3);
    let (outcome, _) = verify(publications, &honest, Some(&ledger)).unwrap();
    assert_eq!(outcome, all);

    // The attack: the newest stale body is deleted and its entry lowered.
    let attacked = tree(publications, |_, body| {
        body == older.as_slice() || body == current_newest.as_slice()
    });
    let mut recorder = Recorder::default();
    for mut entry in ledger.entries().iter().cloned() {
        if entry.target == stale && entry.sha256 == sha(&newest) {
            entry.revision = forged_revision;
        }
        recorder.reference(&entry.target, &entry.sha256, Some(entry.policy_version));
        recorder.facts(entry, true);
    }
    let lowered = recorder.ledger().unwrap().0;
    let failure = message(verify(publications, &attacked, Some(&lowered)));
    assert!(
        failure.contains(&format!(
            "latest signed {stale} body is outside the served tree"
        )),
        "{failure}"
    );
    // Also refused with the honest ledger: the latest named body is required.
    let failure = message(verify(publications, &attacked, Some(&ledger)));
    assert!(
        failure.contains("body is outside the served tree"),
        "{failure}"
    );
}

#[test]
fn a_lowered_entry_cannot_replace_the_latest_legacy_body_after_the_cutover() {
    latest_named_body_is_required(&carriers(false, 2), LEGACY_TARGET, COMPACT_TARGET);
}

#[test]
fn a_lowered_entry_cannot_replace_the_latest_compact_body_after_a_legacy_return() {
    latest_named_body_is_required(&legacy_return(), COMPACT_TARGET, LEGACY_TARGET);
}

/// Design 3.2: a proposed carrier may reuse a historical listing revision only
/// with that revision's exact identity, so a compact successor cannot take a
/// revision a manifest already published (or the reverse).
#[test]
fn a_proposed_carrier_cannot_reuse_a_revision_another_carrier_published() {
    let withdrawn: Vec<String> = Vec::new();
    let legacy_body = legacy(3, &withdrawn, "r3");
    let mut floors = HistoricalRevisionFloors::default();
    // Revision 9 was published by a manifest: its identity is the manifest digest.
    floors.listing_revisions.insert(9, "f".repeat(64));
    floors.listing_revisions.insert(3, sha(&legacy_body));
    let proposal = |compact_revision: u64| {
        [
            (LEGACY_TARGET.to_owned(), legacy_body.clone()),
            (
                COMPACT_TARGET.to_owned(),
                compact(compact_revision, &withdrawn, "next", 6),
            ),
        ]
        .into_iter()
        .collect::<Files>()
    };
    let failure = floors
        .check_proposed_revisions(&proposal(9))
        .unwrap_err()
        .to_string();
    assert!(
        failure.contains("already published by another carrier"),
        "{failure}"
    );
    floors.check_proposed_revisions(&proposal(10)).unwrap();
    // Legacy and compact at one revision decode to the same bytes, as today.
    floors
        .check_proposed_revisions(
            &[(LEGACY_TARGET.to_owned(), legacy_body.clone())]
                .into_iter()
                .collect::<Files>(),
        )
        .unwrap();
}

/// History verification of the manifest carrier (design 3.2, 6.1): consecutive
/// policy versions may name the same manifest; the floor rises with the newest
/// manifest; a body carrier revision that a manifest published equivocates;
/// a superseded manifest body is pruned and ledger-backed like compact.
#[test]
fn history_observes_the_manifest_as_its_own_windowed_carrier() {
    use portcove_listing_carrier::manifest::{MANIFEST_TARGET, ManifestInput, encode_manifest};
    let withdrawn: Vec<String> = Vec::new();
    let rows = [json!({"id": "row", "name": "Manifest"})];
    let manifest = |revision: u64| {
        encode_manifest(
            &ManifestInput {
                listing_revision: revision,
                listing_format: 15,
                issued_at: 1,
                withdrawn_ids: &withdrawn,
                listings: &rows,
            },
            None,
        )
        .unwrap()
        .bytes
    };
    let body = |revision: u64| legacy(revision, &withdrawn, "r3");
    let publication = |version: u64, compact_revision: u64, manifest_revision: Option<u64>| {
        let mut bodies = vec![
            (LEGACY_TARGET, body(3)),
            (
                COMPACT_TARGET,
                compact(
                    compact_revision,
                    &withdrawn,
                    &format!("r{compact_revision}"),
                    6,
                ),
            ),
        ];
        if compact_revision == 3 {
            bodies[1].1 = compact(3, &withdrawn, "r3", 6);
        }
        if let Some(revision) = manifest_revision {
            bodies.push((MANIFEST_TARGET, manifest(revision)));
        }
        Publication { version, bodies }
    };
    let history = vec![
        publication(1, 3, None),
        publication(2, 3, Some(9)),
        // The next version names the exact same manifest.
        publication(3, 3, Some(9)),
        publication(4, 10, Some(11)),
    ];
    let files = tree(&history, |_, _| true);
    let (_, floors) = verify(&history, &files, None).unwrap();
    let floor = floors.manifest_listing.as_ref().unwrap();
    assert_eq!(floor.revision, 11);
    assert_eq!(floor.decoded_sha256, sha(&manifest(11)));
    assert_eq!(floors.compact_listing.as_ref().unwrap().revision, 10);
    floors.check_ledger_floors().unwrap();

    // A compact that reuses the manifest's revision 11 equivocates.
    let mut collided = history.clone();
    collided.push(publication(5, 11, Some(12)));
    let files = tree(&collided, |_, _| true);
    let failure = verify(&collided, &files, None).err().unwrap().to_string();
    assert!(failure.contains("equivocates"), "{failure}");

    // Manifest bodies are windowed like compact: with the ledger built while
    // every body was served, the superseded manifest may leave the tree and
    // verification is identical; without it the pruned body is missing.
    let (complete, _) = verify(&history, &files_all(&history), None).unwrap();
    let ledger = Ledger::parse(&complete.ledger).unwrap();
    let superseded = sha(&manifest(9));
    let window = tree(&history, |target, body| {
        !(target == MANIFEST_TARGET && sha(body) == superseded)
    });
    let (pruned, pruned_floors) = verify(&history, &window, Some(&ledger)).unwrap();
    assert_eq!(pruned, complete);
    assert_eq!(
        pruned_floors.manifest_listing.as_ref().unwrap().revision,
        11
    );
    let failure = verify(&history, &window, None).err().unwrap().to_string();
    assert!(failure.contains("missing"), "{failure}");
    // The newest manifest body is never replaceable by its ledger entry.
    let newest = sha(&manifest(11));
    let without_newest = tree(&history, |target, body| {
        !(target == MANIFEST_TARGET && sha(body) == newest)
    });
    let failure = verify(&history, &without_newest, Some(&ledger))
        .err()
        .unwrap()
        .to_string();
    assert!(failure.contains("outside the served tree"), "{failure}");

    // Ledger edits by a keyless writer fail closed for a pruned manifest.
    let edited = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut document: serde_json::Value = serde_json::from_slice(&complete.ledger).unwrap();
        for entry in document["entries"].as_array_mut().unwrap() {
            if entry["sha256"] == superseded {
                change(entry);
            }
        }
        Ledger::parse(
            &crate::definition_repository::io::canonical(&serde_json::to_vec(&document).unwrap())
                .unwrap(),
        )
    };
    // A forged decoded digest, which could otherwise hide an equivocation
    // with another carrier's body at the same revision, is malformed.
    let forged = edited(&|entry| entry["decoded_sha256"] = json!("0".repeat(64)));
    assert!(message(forged).contains("identity is malformed"));
    // A raised revision for the pruned manifest exceeds the served floor.
    let raised = edited(&|entry| entry["revision"] = json!(20)).unwrap();
    let failure = verify(&history, &window, Some(&raised))
        .err()
        .unwrap()
        .to_string();
    assert!(failure.contains("outside the served tree"), "{failure}");
}

/// A manifest ledger entry is bounded by the manifest's own byte bound, not
/// the 65,536-byte policy bound, so a large published manifest never stops
/// history verification.
#[test]
fn a_manifest_ledger_entry_above_the_policy_bound_parses() {
    use portcove_listing_carrier::manifest::{MANIFEST_TARGET, MAX_MANIFEST_BYTES};
    let digest = "a".repeat(64);
    let document = |length: usize| {
        crate::definition_repository::io::canonical(
            &serde_json::to_vec(&json!({
                "ledger_schema": 1,
                "kind": "catalog-listing-floor-ledger",
                "entries": [{
                    "policy_version": 1,
                    "target": MANIFEST_TARGET,
                    "sha256": digest,
                    "length": length,
                    "revision": 2,
                    "decoded_sha256": digest,
                    "withdrawn_ids_count": 0,
                    "withdrawn_ids_sha256": withdrawn_digest(&BTreeSet::new()),
                }],
            }))
            .unwrap(),
        )
        .unwrap()
    };
    assert!(Ledger::parse(&document(70_000)).is_ok());
    assert!(Ledger::parse(&document(MAX_MANIFEST_BYTES)).is_ok());
    assert!(Ledger::parse(&document(MAX_MANIFEST_BYTES + 1)).is_err());
}

fn files_all(publications: &[Publication]) -> PublicHistory {
    tree(publications, |_, _| true)
}

/// T-PUB (#9700): 3,000 publications with compact alone, then the manifest
/// beside it, then a return to compact. Every publication is admitted against
/// the floors of all earlier ones; carriers never share a revision; floors only
/// rise; and the body window with the ledger verifies exactly as the complete
/// served tree does.
#[test]
fn manifest_publications_keep_distinct_rising_floors_through_the_window() {
    use portcove_listing_carrier::manifest::{MANIFEST_TARGET, ManifestInput, encode_manifest};
    const ACTIVATION: u64 = 1_000;
    const RETURN: u64 = 2_600;
    let manifest = |revision: u64, withdrawn: &[String], label: &str| {
        encode_manifest(
            &ManifestInput {
                listing_revision: revision,
                listing_format: 15,
                issued_at: revision,
                withdrawn_ids: withdrawn,
                listings: &[json!({"id": "row", "name": label})],
            },
            None,
        )
        .unwrap()
        .bytes
    };
    let mut publications = Vec::new();
    let mut withdrawn: Vec<String> = Vec::new();
    // Legacy alone at revision 1, then compact activated beside it at 2.
    let legacy_body = legacy(1, &withdrawn, "c1");
    let mut compact_revision = 2;
    let mut compact_body = compact(2, &withdrawn, "c2", 6);
    let mut manifest_body: Option<(u64, Vec<u8>)> = None;
    for version in 1..=PUBLICATIONS {
        let manifest_named = (ACTIVATION..RETURN).contains(&version);
        if version == 1_700 {
            withdrawn.push("withdrawn-row".into());
        }
        let changed = version > 2 && (version % 3 == 0 || version == 1_700 || version == RETURN);
        if changed {
            // A changed compact rises above every carrier's published revision.
            let floor = manifest_body
                .as_ref()
                .map_or(compact_revision, |(revision, _)| {
                    (*revision).max(compact_revision)
                });
            compact_revision = floor + 1;
            compact_body = compact(compact_revision, &withdrawn, &format!("c{version}"), 6);
        }
        if manifest_named && (changed || manifest_body.is_none()) {
            let revision = compact_revision + 1;
            manifest_body = Some((
                revision,
                manifest(revision, &withdrawn, &format!("m{version}")),
            ));
        }
        // The signer keeps the frozen legacy target beside compact, exactly
        // as the publisher republishes it.
        let mut bodies = vec![(LEGACY_TARGET, legacy_body.clone())];
        if version > 1 {
            bodies.push((COMPACT_TARGET, compact_body.clone()));
        }
        if manifest_named {
            bodies.push((MANIFEST_TARGET, manifest_body.as_ref().unwrap().1.clone()));
        }
        publications.push(Publication { version, bodies });
    }

    // Admission: each publication against the floors of every earlier one.
    let mut floors = HistoricalRevisionFloors::default();
    let mut served = PublicHistory::default();
    let current = AuthenticatedTargets::default();
    let mut previous_floors: (u64, u64) = (0, 0);
    for publication in &publications {
        if publication.version > 1 {
            listings(&floors, &publication.bodies).unwrap_or_else(|error| {
                panic!("publication {} refused: {error}", publication.version)
            });
        }
        for (target, body) in &publication.bodies {
            served.insert(public_target_path(target, body).unwrap(), body);
        }
        floors
            .observe(
                &served,
                &current,
                "official-policy.json",
                publication.version,
                &descriptor(publication),
            )
            .unwrap();
        let now = (
            floors.compact_listing.as_ref().map_or(0, |f| f.revision),
            floors.manifest_listing.as_ref().map_or(0, |f| f.revision),
        );
        assert!(now.0 >= previous_floors.0 && now.1 >= previous_floors.1);
        previous_floors = now;
    }
    assert_eq!(
        floors.compact_listing.as_ref().unwrap().revision,
        compact_revision
    );
    assert!(compact_revision > manifest_body.as_ref().unwrap().0);

    // Equal-revision reuse across carriers was refused above; also the
    // obvious violations are refused at the end of the history.
    let last = floors.compact_listing.as_ref().unwrap().revision;
    for proposal in [
        vec![
            (LEGACY_TARGET, legacy_body.clone()),
            (COMPACT_TARGET, compact(last - 1, &withdrawn, "old", 6)),
        ],
        vec![
            (LEGACY_TARGET, legacy_body.clone()),
            (COMPACT_TARGET, compact(last + 1, &[], "forgot", 6)),
        ],
        vec![
            (LEGACY_TARGET, legacy_body.clone()),
            (COMPACT_TARGET, compact(last + 1, &withdrawn, "next", 6)),
            (MANIFEST_TARGET, manifest(last + 1, &withdrawn, "same")),
        ],
    ] {
        assert!(listings(&floors, &proposal).is_err());
    }

    // The window: complete and windowed trees verify identically.
    let complete = tree(&publications, |_, _| true);
    let (all, _) = verify(&publications, &complete, None).unwrap();
    let ledger = Ledger::parse(&all.ledger).unwrap();
    assert_eq!(ledger.len(), complete.len());
    let keep = newest_only(&publications);
    let window = tree(&publications, |target, body| {
        keep.contains(&(target.to_owned(), sha(body)))
    });
    assert_eq!(window.len(), 3);
    let (pruned, pruned_floors) = verify(&publications, &window, Some(&ledger)).unwrap();
    assert_eq!(pruned, all);
    assert_eq!(
        pruned_floors.manifest_listing, floors.manifest_listing,
        "the manifest floor survives pruning"
    );
}
