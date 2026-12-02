use std::collections::BTreeSet;

use super::*;

fn project(id: &str, name: &str, description: Option<&str>) -> ProviderProject {
    ProviderProject {
        listing: Some(ProviderListing {
            description: description.map(str::to_owned),
            categories: vec!["Textures".into()],
            artwork: Some(format!("https://images.example/{id}.png")),
            ..ProviderListing::default()
        }),
        provider: "gamebanana".into(),
        project_id: id.into(),
        name: name.into(),
        version: None,
        game_id: Some("16121".into()),
        updated_at: 0,
        obsolete: false,
        status_unknown: None,
        profile_url: format!("https://gamebanana.com/mods/{id}"),
        submitter: None,
        files: Vec::new(),
        unreadable_files: 0,
    }
}

fn layout() -> (tempfile::TempDir, Layout) {
    let root = tempfile::tempdir().unwrap();
    let layout = Layout::for_user(&root.path().join("users").join("shipwright"));
    (root, layout)
}

fn installed(ids: &[&str]) -> BTreeSet<(String, String)> {
    ids.iter()
        .map(|id| ("gamebanana".to_owned(), (*id).to_owned()))
        .collect()
}

#[test]
fn installed_rows_get_only_their_own_projects_presentation() {
    let (_root, layout) = layout();
    assert!(
        select(&layout, &installed(&["42"])).is_empty(),
        "no file yet"
    );
    record(
        &layout,
        [
            &project("42", "HD Link", None),
            &project("43", "Quiet Ocean", None),
        ],
        10,
    );
    let rows = select(&layout, &installed(&["42"]));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "HD Link");
    assert_eq!(
        rows[0]
            .listing
            .as_ref()
            .and_then(|listing| listing.artwork.as_deref()),
        Some("https://images.example/42.png")
    );
    assert!(select(&layout, &BTreeSet::new()).is_empty());
}

#[test]
fn a_newer_observation_wins_and_a_catalog_page_keeps_a_known_description() {
    let (_root, layout) = layout();
    record(
        &layout,
        [&project("42", "HD Link", Some("Sharper textures."))],
        20,
    );
    record(&layout, [&project("42", "Old name", None)], 10);
    assert_eq!(
        select(&layout, &installed(&["42"]))[0].name,
        "HD Link",
        "older is ignored"
    );
    record(&layout, [&project("42", "HD Link 2", None)], 30);
    let row = &select(&layout, &installed(&["42"]))[0];
    assert_eq!(row.name, "HD Link 2");
    assert_eq!(row.observed_at, 30);
    assert_eq!(
        row.listing
            .as_ref()
            .and_then(|listing| listing.description.as_deref()),
        Some("Sharper textures."),
        "a page without a description does not erase the known one"
    );
}

#[test]
fn an_unreadable_or_foreign_file_reads_as_empty_and_is_replaced() {
    let (_root, layout) = layout();
    std::fs::create_dir_all(layout.store()).unwrap();
    std::fs::write(path(&layout), b"not json").unwrap();
    assert!(select(&layout, &installed(&["42"])).is_empty());
    std::fs::write(path(&layout), br#"{"format_version":99,"entries":[]}"#).unwrap();
    assert!(
        select(&layout, &installed(&["42"])).is_empty(),
        "unknown format"
    );
    record(&layout, [&project("42", "HD Link", None)], 10);
    assert_eq!(select(&layout, &installed(&["42"])).len(), 1);
}

#[test]
fn the_sidecar_keeps_the_most_recently_observed_projects() {
    let (_root, layout) = layout();
    let older: Vec<_> = (0..MAX_ENTRIES)
        .map(|index| project(&index.to_string(), "Mod", None))
        .collect();
    record(&layout, &older, 1);
    record(&layout, [&project("newest", "Newest mod", None)], 2);
    let mut all: BTreeSet<_> = (0..MAX_ENTRIES)
        .map(|index| ("gamebanana".to_owned(), index.to_string()))
        .collect();
    all.insert(("gamebanana".to_owned(), "newest".to_owned()));
    let kept = select(&layout, &all);
    assert_eq!(kept.len(), MAX_ENTRIES, "one older entry was dropped");
    assert!(kept.iter().any(|entry| entry.project == "newest"));
}

#[test]
fn a_large_sidecar_drops_its_oldest_entries_to_stay_readable() {
    let snapshot = |id: usize| ProviderListingSnapshot {
        provider: "gamebanana".into(),
        project: id.to_string(),
        name: "Mod".repeat(50),
        listing: None,
        observed_at: 100 - id as i64,
    };
    let mut store = Store {
        format_version: FORMAT_VERSION,
        entries: (0..40).map(snapshot).collect(),
    };
    let bytes = encode_within(&mut store, 2_000).unwrap();
    assert!(bytes.len() <= 2_000);
    assert!(!store.entries.is_empty() && store.entries.len() < 40);
    assert_eq!(store.entries[0].project, "0", "the newest entry is kept");
}
