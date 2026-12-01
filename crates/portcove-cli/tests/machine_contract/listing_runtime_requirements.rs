//! `catalog inspect-listing-artifact` reports the Microsoft runtimes each
//! Windows desktop player in a release package requires (#9748), from
//! synthetic PE images only.

use std::io::Write as _;

use serde_json::{Value, json};

use super::{json_stdout, portcove};

const X64: u16 = 0x8664;
const X86: u16 = 0x014c;
const SECTION_ADDRESS: u32 = 0x1000;
const SECTION_OFFSET: usize = 0x200;

/// A minimal Windows console PE image whose single section holds its import
/// table and names.
fn pe(machine: u16, imports: &[&str], dll: bool) -> Vec<u8> {
    let plus = machine != X86;
    let optional_size: usize = if plus { 240 } else { 224 };
    let mut image = vec![0_u8; SECTION_OFFSET];
    image[..2].copy_from_slice(b"MZ");
    image[0x3c..0x40].copy_from_slice(&0x40_u32.to_le_bytes());
    image[0x40..0x44].copy_from_slice(b"PE\0\0");
    let coff = 0x44;
    image[coff..coff + 2].copy_from_slice(&machine.to_le_bytes());
    image[coff + 2..coff + 4].copy_from_slice(&1_u16.to_le_bytes());
    image[coff + 16..coff + 18].copy_from_slice(&(optional_size as u16).to_le_bytes());
    let characteristics: u16 = if dll { 0x2002 } else { 0x0002 };
    image[coff + 18..coff + 20].copy_from_slice(&characteristics.to_le_bytes());
    let optional = coff + 20;
    image[optional..optional + 2]
        .copy_from_slice(&(if plus { 0x20b_u16 } else { 0x10b }).to_le_bytes());
    image[optional + 60..optional + 64].copy_from_slice(&(SECTION_OFFSET as u32).to_le_bytes());
    // Windows console subsystem.
    image[optional + 68..optional + 70].copy_from_slice(&3_u16.to_le_bytes());
    let (count, directories) = if plus { (108, 112) } else { (92, 96) };
    image[optional + count..optional + count + 4].copy_from_slice(&16_u32.to_le_bytes());
    let import = optional + directories + 8;
    image[import..import + 4].copy_from_slice(&SECTION_ADDRESS.to_le_bytes());
    let mut section = vec![0_u8; (imports.len() + 1) * 20];
    for (index, name) in imports.iter().enumerate() {
        let address = SECTION_ADDRESS + section.len() as u32;
        section.extend_from_slice(name.as_bytes());
        section.push(0);
        let descriptor = index * 20;
        section[descriptor + 12..descriptor + 16].copy_from_slice(&address.to_le_bytes());
        section[descriptor..descriptor + 4].copy_from_slice(&1_u32.to_le_bytes());
    }
    let header = optional + optional_size;
    image[header + 8..header + 12].copy_from_slice(&(section.len() as u32).to_le_bytes());
    image[header + 12..header + 16].copy_from_slice(&SECTION_ADDRESS.to_le_bytes());
    image[header + 16..header + 20].copy_from_slice(&(section.len() as u32).to_le_bytes());
    image[header + 20..header + 24].copy_from_slice(&(SECTION_OFFSET as u32).to_le_bytes());
    image.extend_from_slice(&section);
    image
}

/// Inspect a zip of `entries` and return each player's path and
/// `runtime_requirements` value.
fn inspect(entries: &[(&str, Vec<u8>)]) -> Vec<(String, Value)> {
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
    let digest = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&bytes));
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
            &digest,
        ],
    );
    assert!(output.status.success(), "{output:?}");
    assert!(!library.exists(), "inspection opens no library");
    let response = json_stdout(&output);
    assert_eq!(response["command"], "catalog.inspect-listing-artifact");
    response["data"]["player_candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|player| {
            (
                player["path"].as_str().unwrap().to_owned(),
                player
                    .get("runtime_requirements")
                    .cloned()
                    .unwrap_or(Value::Null),
            )
        })
        .collect()
}

#[test]
fn listing_inspection_reports_each_runtime_family_a_windows_player_requires() {
    let players = inspect(&[
        (
            "v14/Game.exe",
            pe(X64, &["KERNEL32.dll", "VCRUNTIME140.dll"], false),
        ),
        (
            "legacy/Game.exe",
            pe(X86, &["msvcr120.dll", "MSVCP110.dll", "msvcr100.dll"], false),
        ),
        ("directx/Game.exe", pe(X64, &["engine.dll"], false)),
        ("directx/engine.dll", pe(X64, &["d3dx9_43.dll"], true)),
        ("dotnet/Game.exe", pe(X64, &["kernel32.dll"], false)),
        (
            "dotnet/Game.runtimeconfig.json",
            br#"{"runtimeOptions":{"framework":{"name":"Microsoft.WindowsDesktop.App","version":"8.0.4"}}}"#
                .to_vec(),
        ),
        ("none/Game.exe", pe(X64, &["vcruntime140.dll"], false)),
        ("none/vcruntime140.dll", pe(X64, &[], true)),
        ("partial/Game.exe", pe(X64, &["engine.dll"], false)),
        ("partial/engine.dll", b"MZ truncated".to_vec()),
    ]);
    let by_path = players
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(
        by_path["v14/game.exe"],
        json!({"inspection": "complete", "requirements": [
            {"runtime": "visual_cpp_2015_or_later", "architecture": "x64", "files": ["vcruntime140.dll"]},
        ]})
    );
    assert_eq!(
        by_path["legacy/game.exe"],
        json!({"inspection": "complete", "requirements": [
            {"runtime": "visual_cpp_2013", "architecture": "x86", "files": ["msvcr120.dll"]},
            {"runtime": "visual_cpp_2012", "architecture": "x86", "files": ["msvcp110.dll"]},
            {"runtime": "visual_cpp_2010", "architecture": "x86", "files": ["msvcr100.dll"]},
        ]})
    );
    assert_eq!(
        by_path["directx/game.exe"],
        json!({"inspection": "complete", "requirements": [
            {"runtime": "directx_june_2010", "architecture": "x64", "files": ["d3dx9_43.dll"]},
        ]})
    );
    assert_eq!(
        by_path["dotnet/game.exe"],
        json!({"inspection": "complete", "requirements": [{
            "runtime": "dotnet",
            "architecture": "x64",
            "framework": {"name": "Microsoft.WindowsDesktop.App", "version": "8.0.4"},
        }]})
    );
    // None required, and unknown, stay distinct.
    assert_eq!(
        by_path["none/game.exe"],
        json!({"inspection": "complete", "requirements": []})
    );
    assert_eq!(
        by_path["partial/game.exe"],
        json!({"inspection": "partial", "requirements": []})
    );
    assert_eq!(by_path.len(), 6, "shipped DLLs are not players");
}
