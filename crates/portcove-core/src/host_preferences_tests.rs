use super::*;

#[test]
fn favorites_follow_library_identity_across_restart_and_root_rename() {
    let temp = tempfile::tempdir().unwrap();
    let first_root = temp.path().join("first-library");
    let second_root = temp.path().join("second-library");
    let first_id = crate::Library::open(first_root.clone())
        .unwrap()
        .identity_record()
        .unwrap()
        .id;
    let second_id = crate::Library::open(second_root.clone())
        .unwrap()
        .identity_record()
        .unwrap()
        .id;
    let first_database = fs::read(first_root.join("portcove.sqlite3")).unwrap();
    let second_database = fs::read(second_root.join("portcove.sqlite3")).unwrap();
    let path = temp.path().join("config/preferences.json");
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    assert!(store.favorite_ports(&first_id).unwrap().is_empty());
    assert!(!path.parent().unwrap().exists());
    store
        .set_favorite(&first_id, "opengoal-jak1", true)
        .unwrap();
    // A nonmember or temporarily retired port remains a private stable ID.
    store
        .set_favorite(&first_id, "temporarily-absent-port", true)
        .unwrap();
    store.set_library(&second_root).unwrap();
    assert!(store.favorite_ports(&second_id).unwrap().is_empty());
    store
        .set_favorite(&second_id, "opengoal-jak1", true)
        .unwrap();
    store.set_library(&first_root).unwrap();
    assert_eq!(
        fs::read(first_root.join("portcove.sqlite3")).unwrap(),
        first_database
    );
    assert_eq!(
        fs::read(second_root.join("portcove.sqlite3")).unwrap(),
        second_database
    );
    let renamed = temp.path().join("renamed-library");
    fs::rename(&first_root, &renamed).unwrap();
    assert_eq!(
        crate::Library::open(renamed)
            .unwrap()
            .identity_record()
            .unwrap()
            .id,
        first_id
    );
    let restarted = HostPreferenceStore::new(path).unwrap();
    assert_eq!(
        restarted.favorite_ports(&first_id).unwrap(),
        BTreeSet::from([
            "opengoal-jak1".to_owned(),
            "temporarily-absent-port".to_owned()
        ])
    );
    restarted
        .set_favorite(&first_id, "opengoal-jak1", false)
        .unwrap();
    assert_eq!(
        restarted.favorite_ports(&first_id).unwrap(),
        BTreeSet::from(["temporarily-absent-port".to_owned()])
    );
    assert_eq!(
        restarted.favorite_ports(&second_id).unwrap(),
        BTreeSet::from(["opengoal-jak1".to_owned()])
    );
}

#[test]
fn favorite_updates_preserve_compatible_preferences_and_clear_only_the_choice() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    fs::write(
        &path,
        br#"{"format_version":1,"library_root":null,"locale":"en","future_setting":{"enabled":true}}"#,
    )
    .unwrap();
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    let id = uuid::Uuid::new_v4().simple().to_string();
    store.set_favorite(&id, "independent-port", true).unwrap();
    store.set_favorite(&id, "independent-port", true).unwrap();
    store.set_locale_preference(Some("fr")).unwrap();
    store.clear_library().unwrap();
    assert_eq!(store.favorite_ports(&id).unwrap().len(), 1);
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["format_version"], 1);
    assert_eq!(value["future_setting"]["enabled"], true);
    assert_eq!(value["locale"], "fr");
    store.set_favorite(&id, "independent-port", false).unwrap();
    store.set_favorite(&id, "independent-port", false).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(value.get(FAVORITES_KEY).is_none());
    assert_eq!(value["future_setting"]["enabled"], true);
    store.set_favorite(&id, "independent-port", true).unwrap();
    store.reset().unwrap();
    assert!(store.favorite_ports(&id).unwrap().is_empty());
}

#[test]
fn malformed_favorites_do_not_block_unrelated_preferences_or_get_silently_erased() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let selected = temp.path().join("selected");
    fs::create_dir(&selected).unwrap();
    let id = uuid::Uuid::new_v4().simple().to_string();
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    for favorites in [
        serde_json::json!("invalid"),
        serde_json::json!({"not-a-library-uuid": ["independent-port"]}),
        serde_json::json!({id.clone(): ["Port Display Name"]}),
        serde_json::json!({id.clone(): [7]}),
    ] {
        let bytes = serde_json::to_vec(&serde_json::json!({
            "format_version": 1, "library_root": selected, "locale": "en",
            FAVORITES_KEY: favorites
        }))
        .unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(store.load().is_ok());
        assert_eq!(
            store.resolve(None, &selected).unwrap().source,
            LibrarySelectionSource::Saved
        );
        assert_eq!(store.locale_preference().unwrap().as_deref(), Some("en"));
        assert_eq!(
            store.favorite_ports(&id).unwrap_err().code,
            crate::ErrorCode::State
        );
        assert!(store.set_favorite(&id, "independent-port", true).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        store.set_locale_preference(Some("fr")).unwrap();
        store.clear_library_or_reset_invalid().unwrap();
        let value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(value[FAVORITES_KEY], favorites);
        assert_eq!(value["locale"], "fr");
    }
}

#[test]
fn invalid_favorite_identities_fail_before_creating_preference_storage() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("config/preferences.json");
    let store = HostPreferenceStore::new(path).unwrap();
    let id = "123456789abc4def8123456789abcdef".to_owned();
    for invalid in [
        "".to_owned(),
        "library-name".to_owned(),
        id.to_uppercase(),
        uuid::Uuid::parse_str(&id).unwrap().to_string(),
    ] {
        assert_eq!(
            store.favorite_ports(&invalid).unwrap_err().code,
            crate::ErrorCode::Usage
        );
        assert!(
            store
                .set_favorite(&invalid, "independent-port", true)
                .is_err()
        );
    }
    for invalid in ["", "Port Title", "../port", "other/port"] {
        assert_eq!(
            store.set_favorite(&id, invalid, true).unwrap_err().code,
            crate::ErrorCode::Usage
        );
    }
    assert!(!temp.path().join("config").exists());
}

#[test]
fn concurrent_favorite_changes_preserve_other_libraries_and_unrelated_writes() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    let id = uuid::Uuid::new_v4().simple().to_string();
    let other_id = uuid::Uuid::new_v4().simple().to_string();
    store.set_favorite(&other_id, "other-port", true).unwrap();
    for worker in 0..8 {
        store
            .set_favorite(&id, &format!("old-{worker}"), true)
            .unwrap();
    }
    let barrier = std::sync::Barrier::new(9);
    std::thread::scope(|scope| {
        for worker in 0..8 {
            let writer = HostPreferenceStore::new(path.clone()).unwrap();
            let barrier = &barrier;
            let id = &id;
            scope.spawn(move || {
                barrier.wait();
                writer
                    .set_favorite(id, &format!("old-{worker}"), false)
                    .unwrap();
                writer
                    .set_favorite(id, &format!("new-{worker}"), true)
                    .unwrap();
            });
        }
        let writer = HostPreferenceStore::new(path.clone()).unwrap();
        let barrier = &barrier;
        scope.spawn(move || {
            barrier.wait();
            writer.set_locale_preference(Some("fr")).unwrap();
        });
    });
    assert_eq!(
        store.favorite_ports(&id).unwrap(),
        (0..8).map(|worker| format!("new-{worker}")).collect()
    );
    assert_eq!(
        store.favorite_ports(&other_id).unwrap(),
        BTreeSet::from(["other-port".to_owned()])
    );
    assert_eq!(store.locale_preference().unwrap().as_deref(), Some("fr"));
}

#[test]
fn favorite_publication_failure_preserves_the_previous_document() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let bytes = serde_json::to_vec(&serde_json::json!({
        "format_version": 1, "library_root": null, "padding": "a".repeat(MAX_BYTES as usize - 80)
    }))
    .unwrap();
    assert!(bytes.len() < MAX_BYTES as usize);
    fs::write(&path, &bytes).unwrap();
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    let id = uuid::Uuid::new_v4().simple().to_string();
    assert_eq!(
        store
            .set_favorite(&id, "independent-port", true)
            .unwrap_err()
            .code,
        crate::ErrorCode::State
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(store.favorite_ports(&id).unwrap().is_empty());
    assert_eq!(
        store.resolve(None, temp.path()).unwrap().source,
        LibrarySelectionSource::PlatformDefault
    );
}

#[test]
fn preference_restart_precedence_and_reset_never_mutate_libraries() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let saved = temp.path().join("saved-library");
    let default = temp.path().join("default-library");
    let explicit = temp.path().join("invocation-library");
    for root in [&saved, &default, &explicit] {
        fs::create_dir(root).unwrap();
    }
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    assert_eq!(
        store.resolve(None, &default).unwrap().source,
        LibrarySelectionSource::PlatformDefault
    );
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 3);
    store.set_library(&saved).unwrap();
    let restarted = HostPreferenceStore::new(path).unwrap();
    let saved_canonical = fs::canonicalize(&saved).unwrap();
    assert_eq!(
        restarted.resolve(None, &default).unwrap(),
        LibrarySelection {
            root: saved_canonical,
            source: LibrarySelectionSource::Saved
        }
    );
    assert_eq!(
        restarted.resolve(Some(&explicit), &default).unwrap().source,
        LibrarySelectionSource::Invocation
    );
    assert!(
        restarted
            .resolve(Some(Path::new("relative")), &default)
            .is_err()
    );
    restarted.reset().unwrap();
    assert_eq!(restarted.resolve(None, &default).unwrap().root, default);
    for root in [&saved, &default, &explicit] {
        assert!(root.is_dir());
    }
}

#[test]
fn damaged_or_future_preferences_are_visible_and_explicitly_recoverable() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    let selected = temp.path().join("library");
    fs::create_dir(&selected).unwrap();
    for bytes in [
        b"".as_slice(),
        b"{",
        br#"{"format_version":1,"library_root":"relative"}"#,
        br#"{"format_version":99,"library_root":null}"#,
    ] {
        fs::write(&path, bytes).unwrap();
        assert!(store.load().is_err());
        assert!(store.resolve(None, &selected).is_err());
        assert!(store.set_library(&selected).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(
            store.resolve(Some(&selected), &selected).unwrap().source,
            LibrarySelectionSource::Invocation
        );
        store.reset().unwrap();
        assert_eq!(store.load().unwrap(), HostPreferences::default());
    }
}

#[test]
fn default_library_recovery_does_not_replace_a_non_regular_preference_target() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    fs::create_dir(&path).unwrap();
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    assert!(store.clear_library_or_reset_invalid().is_err());
    assert!(path.is_dir());
}

#[test]
fn compatible_extensions_survive_set_and_private_staging_is_ignored() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    fs::write(
        &path,
        br#"{"format_version":1,"library_root":null,"future_setting":{"enabled":true}}"#,
    )
    .unwrap();
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    // A process dying before publication leaves its sibling outside authority.
    fs::write(temp.path().join(".tmp-interrupted"), b"{").unwrap();
    let chosen = temp.path().join("chosen");
    fs::create_dir(&chosen).unwrap();
    store.set_library(&chosen).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["future_setting"]["enabled"], true);
    assert!(store.load().unwrap().library_root.is_some());
    store.clear_library().unwrap();
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["future_setting"]["enabled"], true);
    assert!(store.load().unwrap().library_root.is_none());
}

#[cfg(unix)]
#[test]
fn preference_and_lock_symlinks_do_not_redirect_writes() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let target = temp.path().join("unrelated");
    fs::write(&target, b"preserve").unwrap();
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    symlink(&target, &path).unwrap();
    assert!(store.load().is_err());
    assert!(store.reset().is_err());
    fs::remove_file(&path).unwrap();
    symlink(&target, temp.path().join("preferences.json.lock")).unwrap();
    let selected = temp.path().join("selected");
    fs::create_dir(&selected).unwrap();
    assert!(store.set_library(&selected).is_err());
    assert_eq!(fs::read(target).unwrap(), b"preserve");
}

#[test]
fn concurrent_set_and_reset_publish_complete_documents() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    let stores = (0..8)
        .map(|_| HostPreferenceStore::new(path.clone()).unwrap())
        .collect::<Vec<_>>();
    let selected = temp.path().join("selected");
    fs::create_dir(&selected).unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
    std::thread::scope(|scope| {
        for (worker, store) in stores.into_iter().enumerate() {
            let barrier = barrier.clone();
            let selected = &selected;
            scope.spawn(move || {
                barrier.wait();
                for _ in 0..8 {
                    if worker % 2 == 0 {
                        store.set_library(selected).unwrap();
                    } else {
                        store.reset().unwrap();
                    }
                }
            });
        }
    });
    let result = store.load().unwrap();
    assert!(
        result.library_root.is_none()
            || result.library_root == Some(fs::canonicalize(&selected).unwrap())
    );
    assert!(selected.is_dir());
}

#[test]
fn poisoned_process_lock_stops_selection_before_preference_path_inspection() {
    let temp = tempfile::tempdir().unwrap();
    let selected = temp.path().join("selected");
    fs::create_dir(&selected).unwrap();
    // This Unicode path passes store construction but every host rejects its NUL
    // at filesystem inspection. It distinguishes inspection from the poisoned
    // writer boundary without a scheduler race or a Windows-only permission probe.
    let store = HostPreferenceStore::new(temp.path().join("preferences\0.json")).unwrap();
    let process_lock = store.process_lock.clone();
    assert!(
        std::thread::spawn(move || {
            let _guard = process_lock.lock().unwrap();
            panic!("poison preference process lock");
        })
        .join()
        .is_err()
    );

    let error = store.set_library(&selected).unwrap_err();
    assert_eq!(error.code, crate::ErrorCode::State);
    assert!(error.message.contains("process lock poisoned"), "{error:?}");
    assert_eq!(error.details["host_preference_operation"], "set_library");
    assert_eq!(error.details["host_preference_phase"], "process-lock");
    assert!(fs::read_dir(&selected).unwrap().next().is_none());
}

#[test]
fn rejected_library_overlap_creates_no_preference_storage() {
    let temp = tempfile::tempdir().unwrap();
    let selected = temp.path().join("selected");
    fs::create_dir(&selected).unwrap();
    for relative in ["preferences.json", "missing/config/preferences.json"] {
        let store = HostPreferenceStore::new(selected.join(relative)).unwrap();
        let error = store.set_library(&selected).unwrap_err();
        assert_eq!(error.code, crate::ErrorCode::Conflict);
        assert!(fs::read_dir(&selected).unwrap().next().is_none());
    }
}

#[test]
fn separately_opened_stores_share_only_the_same_path_lock() {
    let temp = tempfile::tempdir().unwrap();
    let first_path = temp.path().join("first.json");
    let first = HostPreferenceStore::new(first_path.clone()).unwrap();
    let reopened = HostPreferenceStore::new(first_path).unwrap();
    let second = HostPreferenceStore::new(temp.path().join("second.json")).unwrap();

    assert!(Arc::ptr_eq(&first.process_lock, &reopened.process_lock));
    assert!(!Arc::ptr_eq(&first.process_lock, &second.process_lock));
}

#[test]
fn poisoned_process_lock_fails_before_publishing_preferences() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    let process_lock = store.process_lock.clone();
    assert!(
        std::thread::spawn(move || {
            let _guard = process_lock.lock().unwrap();
            panic!("poison preference process lock");
        })
        .join()
        .is_err()
    );

    let error = store.reset().unwrap_err();
    assert_eq!(error.code, crate::ErrorCode::State);
    assert!(error.message.contains("process lock poisoned"));
    assert!(!path.exists());
}

#[test]
fn oversized_and_nonregular_documents_are_rejected_without_replacement() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    fs::write(&path, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
    assert!(store.load().is_err());
    assert!(store.set_library(temp.path()).is_err());
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(store.load().is_err());
    assert!(store.reset().is_err());
    assert!(path.is_dir());
}

#[test]
fn failed_publication_preserves_the_previous_document() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let bytes = serde_json::to_vec(&serde_json::json!({
        "format_version": 1, "library_root": null,
        "padding": "a".repeat(MAX_BYTES as usize - 100)
    }))
    .unwrap();
    assert!(bytes.len() < MAX_BYTES as usize);
    fs::write(&path, &bytes).unwrap();
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    let selected = temp.path().join("a".repeat(200));
    fs::create_dir(&selected).unwrap();
    assert!(store.load().is_ok());
    assert!(store.set_library(&selected).is_err());
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn selected_library_must_be_existing_empty_or_recognizable_and_outside_preferences() {
    let temp = tempfile::tempdir().unwrap();
    let store = HostPreferenceStore::new(temp.path().join("config/preferences.json")).unwrap();
    assert!(store.set_library(&temp.path().join("missing")).is_err());
    let file = temp.path().join("file");
    fs::write(&file, b"not a directory").unwrap();
    assert!(store.set_library(&file).is_err());
    let unrelated = temp.path().join("unrelated");
    fs::create_dir(&unrelated).unwrap();
    fs::write(unrelated.join("keep.txt"), b"preserve").unwrap();
    assert!(store.set_library(&unrelated).is_err());
    assert_eq!(fs::read(unrelated.join("keep.txt")).unwrap(), b"preserve");
    let incompatible = temp.path().join("incompatible");
    fs::create_dir(&incompatible).unwrap();
    fs::write(incompatible.join("portcove.sqlite3"), b"not sqlite").unwrap();
    assert!(store.set_library(&incompatible).is_err());
    assert_eq!(
        fs::read(incompatible.join("portcove.sqlite3")).unwrap(),
        b"not sqlite"
    );
    let config = temp.path().join("config");
    fs::create_dir(&config).unwrap();
    assert!(store.set_library(&config).is_err());
}

#[test]
fn platform_preference_path_is_absolute_and_outside_the_default_library() {
    let preferences = HostPreferenceStore::default_path().unwrap();
    let library = crate::Library::default_root().unwrap();
    assert!(preferences.is_absolute());
    assert_eq!(preferences.file_name().unwrap(), "preferences.json");
    assert!(!preferences.starts_with(library));
}

#[test]
fn host_tool_paths_persist_independently_and_clear_without_erasing_library_choice() {
    let temp = tempfile::tempdir().unwrap();
    let store = HostPreferenceStore::new(temp.path().join("preferences.json")).unwrap();
    let library = temp.path().join("library");
    let executable = temp.path().join("chdman.exe");
    fs::create_dir(&library).unwrap();
    fs::write(&executable, b"tool").unwrap();
    store.set_library(&library).unwrap();
    store
        .set_host_tool_path("chdman", &executable, &"0".repeat(64))
        .unwrap();

    let restarted = HostPreferenceStore::new(temp.path().join("preferences.json")).unwrap();
    assert_eq!(
        restarted.host_tool_path("chdman").unwrap().as_deref(),
        Some(executable.as_path())
    );
    assert!(restarted.load().unwrap().library_root.is_some());
    assert!(
        restarted
            .set_host_tool_path("unknown", &executable, &"0".repeat(64))
            .is_err()
    );

    restarted.clear_host_tool_path("chdman").unwrap();
    assert_eq!(restarted.host_tool_path("chdman").unwrap(), None);
    assert!(restarted.load().unwrap().library_root.is_some());
}

#[test]
fn locale_preference_persists_independently_and_rejects_invalid_tags() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    let library = temp.path().join("library");
    fs::create_dir(&library).unwrap();
    store.set_library(&library).unwrap();

    assert_eq!(store.locale_preference().unwrap(), None);
    store.set_locale_preference(Some("ar-XB")).unwrap();
    assert_eq!(store.locale_preference().unwrap().as_deref(), Some("ar-XB"));

    let restarted = HostPreferenceStore::new(path).unwrap();
    assert_eq!(
        restarted.locale_preference().unwrap().as_deref(),
        Some("ar-XB")
    );
    assert!(restarted.load().unwrap().library_root.is_some());
    for invalid in ["", "en--US", "en_US", "waytoolongsubtag"] {
        assert!(restarted.set_locale_preference(Some(invalid)).is_err());
    }
    assert_eq!(
        restarted.locale_preference().unwrap().as_deref(),
        Some("ar-XB")
    );

    restarted.set_locale_preference(None).unwrap();
    assert_eq!(restarted.locale_preference().unwrap(), None);
    assert!(restarted.load().unwrap().library_root.is_some());
}

#[test]
fn official_catalog_automatic_updates_default_on_and_persist_an_explicit_off() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    // A fresh host and an existing document without the choice are both on.
    assert!(store.official_catalog_automatic_updates().unwrap());
    assert!(!path.exists());
    store.set_locale_preference(Some("en-US")).unwrap();
    assert!(store.official_catalog_automatic_updates().unwrap());

    store.set_official_catalog_automatic_updates(false).unwrap();
    let restarted = HostPreferenceStore::new(path.clone()).unwrap();
    assert!(!restarted.official_catalog_automatic_updates().unwrap());
    assert_eq!(
        restarted.locale_preference().unwrap().as_deref(),
        Some("en-US")
    );

    restarted
        .set_official_catalog_automatic_updates(true)
        .unwrap();
    assert!(restarted.official_catalog_automatic_updates().unwrap());
    assert!(
        !fs::read_to_string(&path)
            .unwrap()
            .contains("official_catalog_automatic_updates")
    );

    fs::write(
        &path,
        br#"{"format_version":1,"library_root":null,"official_catalog_automatic_updates":"later"}"#,
    )
    .unwrap();
    assert!(restarted.official_catalog_automatic_updates().is_err());
    // A malformed choice does not block unrelated preferences.
    assert_eq!(restarted.locale_preference().unwrap(), None);
}

#[test]
fn automatic_installed_update_checks_default_on_and_stay_independent() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    assert!(store.automatic_installed_update_checks().unwrap());
    assert!(!path.exists());

    store.set_automatic_installed_update_checks(false).unwrap();
    let restarted = HostPreferenceStore::new(path.clone()).unwrap();
    assert!(!restarted.automatic_installed_update_checks().unwrap());
    // The catalog choice is separate: turning game checks off leaves it on.
    assert!(restarted.official_catalog_automatic_updates().unwrap());

    restarted
        .set_automatic_installed_update_checks(true)
        .unwrap();
    assert!(restarted.automatic_installed_update_checks().unwrap());
    assert!(
        !fs::read_to_string(&path)
            .unwrap()
            .contains("automatic_installed_update_checks")
    );

    fs::write(
        &path,
        br#"{"format_version":1,"library_root":null,"automatic_installed_update_checks":1}"#,
    )
    .unwrap();
    assert!(restarted.automatic_installed_update_checks().is_err());
    assert!(restarted.official_catalog_automatic_updates().unwrap());
}

#[test]
fn reviewed_startup_choice_never_expands_to_a_full_reset() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    let selected = temp.path().join("selected");
    fs::create_dir(&selected).unwrap();
    store.set_library(&selected).unwrap();
    store.set_locale_preference(Some("fr")).unwrap();
    let previous = store.load().unwrap().library_root.unwrap();

    let invalid = b"{unfinished preference document";
    fs::write(&path, invalid).unwrap();
    assert_eq!(
        store
            .clear_reviewed_library(Some(Some(&previous)))
            .unwrap_err()
            .code,
        crate::ErrorCode::Conflict
    );
    assert_eq!(fs::read(&path).unwrap(), invalid);
    store.clear_reviewed_library(None).unwrap();
    assert_eq!(store.load().unwrap().library_root, None);

    store.set_library(&selected).unwrap();
    store.set_locale_preference(Some("fr")).unwrap();
    assert_eq!(
        store.clear_reviewed_library(None).unwrap_err().code,
        crate::ErrorCode::Conflict
    );
    store.clear_reviewed_library(Some(Some(&previous))).unwrap();
    assert_eq!(store.load().unwrap().library_root, None);
    assert_eq!(store.locale_preference().unwrap().as_deref(), Some("fr"));
}

#[test]
fn reviewed_saved_choice_refuses_to_overwrite_a_concurrent_selection() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    let selected = temp.path().join("selected");
    let other = temp.path().join("other");
    fs::create_dir(&selected).unwrap();
    fs::create_dir(&other).unwrap();
    store.set_library(&other).unwrap();
    let before = fs::read(&path).unwrap();
    assert_eq!(
        store
            .set_reviewed_library(&selected, None)
            .unwrap_err()
            .code,
        crate::ErrorCode::Conflict
    );
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn artwork_downloads_default_on_and_persist_an_explicit_off() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("preferences.json");
    let store = HostPreferenceStore::new(path.clone()).unwrap();
    assert!(store.artwork_downloads().unwrap());
    store.set_artwork_downloads(false).unwrap();
    let restarted = HostPreferenceStore::new(path.clone()).unwrap();
    assert!(!restarted.artwork_downloads().unwrap());
    restarted.set_artwork_downloads(true).unwrap();
    assert!(restarted.artwork_downloads().unwrap());
    assert!(
        !fs::read_to_string(&path)
            .unwrap()
            .contains("artwork_downloads")
    );
    fs::write(
        &path,
        br#"{"format_version":1,"library_root":null,"artwork_downloads":"sometimes"}"#,
    )
    .unwrap();
    assert!(restarted.artwork_downloads().is_err());
}
