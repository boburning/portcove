//! `catalog inspect-listing-artifact` nominates package members whose names
//! look like setup manifests (#9782), with path, size and SHA-256 only. The
//! archive is synthetic; nothing in it is parsed.

use std::io::Write as _;

use serde_json::{Value, json};

use super::{json_stdout, portcove};

fn sha256(bytes: &[u8]) -> String {
    hex::encode(<sha2::Sha256 as sha2::Digest>::digest(bytes))
}

#[test]
fn listing_inspection_nominates_manifest_like_members_by_name_only() {
    let entries: &[(&str, &[u8])] = &[
        ("Game/Build-Info.JSON", b"{\"commit\":"),
        ("Game/game.toml", b"title = 1"),
        ("Game/mods/bundled/fix/manifest.toml", b"id = 'fix'"),
        ("Game/portcove-setup.json", b"not json"),
        ("Game/readme.txt", b"text"),
        ("Game/tools/convert.exe.manifest.json", b"[]"),
    ];
    let temporary = tempfile::tempdir().unwrap();
    let archive = temporary.path().join("Game-v1.0-windows-x64.zip");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
    for (name, bytes) in entries {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap();
    let bytes = std::fs::read(&archive).unwrap();
    let library = temporary.path().join("unopened");
    let output = portcove(
        &library,
        &[
            "--json",
            "catalog",
            "inspect-listing-artifact",
            archive.to_str().unwrap(),
            "--platform",
            "windows-x86-64",
            "--size",
            &bytes.len().to_string(),
            "--sha256",
            &sha256(&bytes),
        ],
    );
    assert!(output.status.success(), "{output:?}");
    assert!(!library.exists(), "inspection opens no library");
    let response = json_stdout(&output);
    assert_eq!(response["command"], "catalog.inspect-listing-artifact");
    let member = |path: &str, display: &str, content: &[u8]| -> Value {
        json!({
            "path": path,
            "display_path": display,
            "size": content.len(),
            "sha256": sha256(content),
        })
    };
    // Bundled mod metadata under the package root's `mods/` is excluded.
    assert_eq!(
        response["data"]["manifest_like_members"],
        json!([
            member(
                "game/build-info.json",
                "Game/Build-Info.JSON",
                b"{\"commit\":"
            ),
            member("game/game.toml", "Game/game.toml", b"title = 1"),
            member(
                "game/portcove-setup.json",
                "Game/portcove-setup.json",
                b"not json"
            ),
            member(
                "game/tools/convert.exe.manifest.json",
                "Game/tools/convert.exe.manifest.json",
                b"[]",
            ),
        ])
    );
}
