//! Scheduled installed-game update checks. Core decides whether the player's
//! choice allows one, which games are due and whether another check is already
//! running; this adapter forwards the request and shapes the same per-game
//! outcomes the player's own check returns.

use schemars::JsonSchema;
use serde::Serialize;

use crate::{
    DesktopResult, DesktopState, blocking_async_service_at_generation, blocking_worker,
    desktop_contract::UpdateCheckOutcome,
};
use portcove_core::{AutomaticUpdateCheckOutcome, AutomaticUpdateCheckTrigger};

/// One scheduled check. `outcomes` holds only the games checked now; every game's
/// durable last result stays in its status.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct AutomaticInstalledUpdateCheck {
    pub(crate) outcome: AutomaticUpdateCheckOutcome,
    pub(crate) outcomes: Vec<UpdateCheckOutcome>,
    /// Unix seconds when the next installed game becomes due, if any is installed.
    pub(crate) next_due_at: Option<i64>,
}

pub(crate) fn outcomes(
    results: Vec<(String, portcove_core::Result<portcove_core::UpdateCheck>)>,
) -> Vec<UpdateCheckOutcome> {
    results
        .into_iter()
        .map(|(port_id, result)| match result {
            Ok(result) => UpdateCheckOutcome {
                port_id,
                ok: true,
                result: Some(result),
                error: None,
                deferred: None,
            },
            Err(error) => UpdateCheckOutcome {
                port_id,
                ok: false,
                result: None,
                deferred: error.update_check_deferral(),
                error: Some(error.into()),
            },
        })
        .collect()
}

/// A scheduled check for the selected library. It never downloads or installs.
#[tauri::command]
pub(crate) async fn check_installed_automatically(
    state: tauri::State<'_, DesktopState>,
    generation: u64,
    trigger: AutomaticUpdateCheckTrigger,
) -> DesktopResult<AutomaticInstalledUpdateCheck> {
    let preferences = state.preferences.as_ref().map_err(Clone::clone)?.clone();
    // GitHub's allowance report costs no allowance. Without it Core still stops at
    // the first throttle; with it Core keeps half of what remains for the player.
    // Core decides; this read only avoids contacting GitHub while checks are off.
    let wanted = preferences
        .automatic_installed_update_checks()
        .unwrap_or(true);
    let allowance = match crate::github_status_observation(&state) {
        Ok(status) if wanted => status.await.ok().and_then(|status| status.rate_limit),
        _ => None,
    }
    .map(|limit| portcove_core::AutomaticCheckAllowance {
        remaining: limit.remaining,
        resets_at: i64::try_from(limit.resets_at).ok(),
    });
    blocking_async_service_at_generation(
        state.inner().clone(),
        generation,
        move |service| async move {
            let check = service
                .check_installed_updates_automatically(&preferences, trigger, allowance)
                .await?;
            Ok(AutomaticInstalledUpdateCheck {
                outcome: check.outcome,
                outcomes: outcomes(check.results),
                next_due_at: check.next_due_at,
            })
        },
    )
    .await
}

/// The host-wide choice Core keeps in host preferences; on unless turned off.
#[tauri::command]
pub(crate) async fn get_automatic_installed_update_checks(
    state: tauri::State<'_, DesktopState>,
) -> DesktopResult<bool> {
    let preferences = state.preferences.as_ref().map_err(Clone::clone)?.clone();
    blocking_worker(move || Ok(preferences.automatic_installed_update_checks()?)).await
}

/// Returns the value now stored, so the caller shows what Core holds.
#[tauri::command]
pub(crate) async fn set_automatic_installed_update_checks(
    state: tauri::State<'_, DesktopState>,
    enabled: bool,
) -> DesktopResult<bool> {
    let preferences = state.preferences.as_ref().map_err(Clone::clone)?.clone();
    blocking_worker(move || {
        preferences.set_automatic_installed_update_checks(enabled)?;
        Ok(preferences.automatic_installed_update_checks()?)
    })
    .await
}
