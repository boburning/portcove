//! Presentation of Core-owned installation generations and their reviewed cleanup.

use portcove_core::{
    Catalog, InstallationGeneration, InstallationGenerationHold, InstallationGenerationInventory,
    InstallationReclamationAbandonment, InstallationReclamationPlan, InstallationReclamationResult,
    ReclaimableGeneration,
};

use crate::human::{clean, format_bytes, port_name};

fn hold(value: InstallationGenerationHold) -> &'static str {
    use InstallationGenerationHold as Hold;
    match value {
        Hold::Active => "the version you play now",
        Hold::Previous => "kept so you can roll back",
        Hold::Staged => "installed and waiting to be switched to",
        Hold::SetupReference => "used by a setup",
        Hold::RecoveryOffer => "offered by a setup to recover an earlier version",
        Hold::SelectedSetup => "used by the selected setup",
        Hold::CarryPending => "saved files are still being carried from it",
        Hold::LifecycleWorkPending => {
            "unfinished install, update or removal work must recover first"
        }
        Hold::LaunchSession => "the game is running",
        Hold::SetupSwitchPending => "an interrupted setup switch must finish first",
        Hold::FilePreservationPending => "a mod file preservation must finish first",
        Hold::ReclamationPending => "an interrupted cleanup must finish first",
        Hold::NotPortcoveOwned => "the folder is not one Portcove manages",
        Hold::PlayerFilesPresent => "the folder has files the game did not ship, such as saves",
        Hold::RecoveryDataPresent => "the folder holds recovery data to preserve",
        Hold::UnclassifiedContents => "the folder contents could not be checked",
        Hold::Missing => "the folder is already missing",
    }
}

fn size(bytes: Option<u64>) -> String {
    bytes.map_or_else(|| "size unknown".into(), format_bytes)
}

fn generation_lines(generation: &InstallationGeneration) -> Vec<String> {
    let mut lines = vec![format!(
        "{} · version {} · {}",
        clean(&generation.install.id),
        clean(&generation.install.version),
        size(generation.bytes_on_disk)
    )];
    if generation.reclaimable {
        lines.push("  Can be removed".into());
    }
    for reason in &generation.holds {
        let mut line = format!("  Kept: {}", hold(reason.hold));
        if let Some(detail) = &reason.detail {
            line.push_str(&format!(" ({})", clean(detail)));
        }
        lines.push(line);
    }
    lines
}

fn reclaim_lines(generations: &[ReclaimableGeneration]) -> Vec<String> {
    generations
        .iter()
        .map(|generation| {
            format!(
                "{} · version {} · {} · {}",
                clean(&generation.install.id),
                clean(&generation.install.version),
                format_bytes(generation.bytes),
                clean(&generation.path.display().to_string())
            )
        })
        .collect()
}

pub(crate) fn inventory(value: &InstallationGenerationInventory, catalog: &Catalog) -> String {
    let mut lines = vec![format!(
        "Installed versions: {}",
        port_name(catalog, &value.port_id)
    )];
    if value.generations.is_empty() {
        lines.push("No managed installed versions are registered.".into());
    }
    for generation in &value.generations {
        lines.extend(generation_lines(generation));
    }
    lines.push(format!(
        "Space that cleanup can free: {}",
        format_bytes(value.reclaimable_bytes)
    ));
    if let Some(pending) = &value.pending_reclamation {
        match (&pending.plan_sha256, &pending.problem) {
            (Some(plan), _) => lines.push(format!(
                "An earlier cleanup was interrupted. Finish it with `installation reclaim {} --expected-plan {}` or cancel it with `installation reclaim-abandon {}`.",
                clean(&value.port_id),
                clean(plan),
                clean(&value.port_id)
            )),
            (None, problem) => lines.push(format!(
                "An earlier cleanup left a record Portcove cannot read ({}). Cancel it with `installation reclaim-abandon {}`.",
                clean(problem.as_deref().unwrap_or("unknown problem")),
                clean(&value.port_id)
            )),
        }
        for generation in &pending.generations {
            let state = match (generation.record_removed, generation.quarantined) {
                (true, _) => "record removed, folder awaiting deletion",
                (false, true) => "folder moved aside",
                (false, false) => "not moved yet",
            };
            lines.push(format!("  {}: {state}", clean(&generation.install_id)));
        }
    }
    lines.join("\n")
}

pub(crate) fn plan(value: &InstallationReclamationPlan, catalog: &Catalog) -> String {
    let mut lines = vec![format!(
        "Review removing superseded versions: {}",
        port_name(catalog, &value.port_id)
    )];
    if value.resumes_interrupted {
        lines.push("This finishes an interrupted cleanup.".into());
    }
    if value.reclaim.is_empty() {
        lines.push("No superseded version can be removed.".into());
    } else {
        lines.push(format!(
            "Removes {} version(s), freeing {}:",
            value.reclaim.len(),
            format_bytes(value.reclaim_bytes)
        ));
        lines.extend(reclaim_lines(&value.reclaim));
    }
    lines.push("Kept versions:".into());
    for generation in value
        .inventory
        .generations
        .iter()
        .filter(|generation| !generation.holds.is_empty())
    {
        lines.extend(generation_lines(generation));
    }
    lines.extend([
        format!("Plan SHA-256: {}", clean(&value.plan_sha256)),
        "Player data, saves, backups and original game files stay in place.".into(),
    ]);
    lines.join("\n")
}

pub(crate) fn result(value: &InstallationReclamationResult, catalog: &Catalog) -> String {
    let mut lines = vec![if value.replayed {
        format!(
            "This cleanup was already done: {}",
            port_name(catalog, &value.port_id)
        )
    } else {
        format!(
            "Removed superseded versions: {}",
            port_name(catalog, &value.port_id)
        )
    }];
    lines.extend(reclaim_lines(&value.reclaimed));
    lines.push(format!("Freed {}", format_bytes(value.reclaimed_bytes)));
    lines.push("Player data, saves and backups stayed in place.".into());
    lines.join("\n")
}

pub(crate) fn abandoned(value: &InstallationReclamationAbandonment, catalog: &Catalog) -> String {
    let mut lines = vec![format!(
        "Cancelled the interrupted cleanup: {}",
        port_name(catalog, &value.port_id)
    )];
    for id in &value.restored {
        lines.push(format!("  {}: folder back in place", clean(id)));
    }
    for item in &value.unrestored {
        let place = item
            .path
            .as_ref()
            .map(|path| format!(" (files at {})", clean(&path.display().to_string())))
            .unwrap_or_default();
        lines.push(format!(
            "  {}: not put back: {}{place}",
            clean(&item.install_id),
            clean(&item.reason)
        ));
    }
    if let Some(record) = &value.preserved_record {
        lines.push(format!(
            "The unreadable cleanup record was kept at {}.",
            clean(&record.display().to_string())
        ));
    }
    lines.push("Nothing was deleted.".into());
    lines.join("\n")
}
