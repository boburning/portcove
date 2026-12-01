//! Scheduled update checks of installed games.
//!
//! Core owns the player's choice, which games are due, one check at a time per
//! process (shared with the player's own "check for updates") and how long a
//! provider throttle defers a game. Adapters only ask. A scheduled check never
//! downloads, stages or activates anything: the game's update policy, including
//! "Install when I run updates", keeps its meaning and is applied only by an
//! explicit player update run.

use std::collections::HashMap;
use std::sync::Mutex;

use schemars::JsonSchema;
use serde::Serialize;

use crate::{PortcoveService, Result, UpdateCheck};

/// A game whose last successful check is younger than this is not due.
pub const AUTOMATIC_UPDATE_CHECK_INTERVAL_SECONDS: i64 = 4 * 60 * 60;
/// A game whose last check failed (for a reason other than a provider throttle)
/// waits this long before a scheduled retry, unless the network just came back.
pub const AUTOMATIC_UPDATE_CHECK_RETRY_SECONDS: i64 = 60 * 60;
/// How long a throttled game waits when the provider did not state its reset.
const ESTIMATED_DEFERRAL_SECONDS: i64 = 15 * 60;

/// One installed-game update check at a time in this process. A scheduled check
/// skips while another runs; a player's check waits for it and then runs its own.
pub(crate) static CHECK_GUARD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Provider throttles learned by scheduled checks, by library and game, kept while
/// Portcove runs. A deferred check is not a verdict, so the durable history does
/// not move the game; this keeps the schedule from asking again before the reset.
static DEFERRED_UNTIL: Mutex<Option<HashMap<(String, String), i64>>> = Mutex::new(None);

/// Why a scheduled check started now. Only `Reconnected` changes the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AutomaticUpdateCheckTrigger {
    Startup,
    Periodic,
    /// The network or the computer came back. A game whose last check failed is
    /// tried again without waiting for its retry interval; throttles still apply.
    Reconnected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AutomaticUpdateCheckOutcome {
    /// The player turned automatic checks off; nothing was contacted or changed.
    TurnedOff,
    /// Another update check is still running; this one was skipped.
    AlreadyRunning,
    /// Every installed game was checked recently enough or is waiting for a reset.
    NothingDue,
    /// The due games were checked. Individual results can still have failed.
    Checked,
}

/// The result of one scheduled check. `results` holds only the games checked now.
#[derive(Debug)]
pub struct AutomaticUpdateCheck {
    pub outcome: AutomaticUpdateCheckOutcome,
    pub results: Vec<(String, Result<UpdateCheck>)>,
    /// Unix seconds when the next installed game becomes due, if any is installed.
    pub next_due_at: Option<i64>,
}

/// When one installed game is next due, from its durable history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DueFacts {
    pub checked_at: Option<i64>,
    pub attempted_at: Option<i64>,
    pub deferred_until: Option<i64>,
    /// When a fresh signed observation showed a package for this game's channel
    /// whose provider digest differs from the installed package's.
    pub observed_change_at: Option<i64>,
}

impl DueFacts {
    /// The earliest Unix second this game may be checked automatically.
    pub(crate) fn due_at(self, trigger: AutomaticUpdateCheckTrigger) -> i64 {
        let fresh_until = self.checked_at.map_or(i64::MIN, |at| {
            at.saturating_add(AUTOMATIC_UPDATE_CHECK_INTERVAL_SECONDS)
        });
        // An attempt newer than the last success failed. Keep the retry spacing so a
        // game that always fails cannot take every turn, except after a reconnect.
        let failed_retry = match (self.attempted_at, trigger) {
            (_, AutomaticUpdateCheckTrigger::Reconnected) => i64::MIN,
            (Some(attempted), _) if self.checked_at.is_none_or(|checked| attempted > checked) => {
                attempted.saturating_add(AUTOMATIC_UPDATE_CHECK_RETRY_SECONDS)
            }
            _ => i64::MIN,
        };
        let deferred = self.deferred_until.unwrap_or(i64::MIN);
        // An observation newer than this game's last check asks for an exact
        // check now. It skips only the success interval: failed-check spacing
        // and throttles still apply, and the check itself decides the result.
        let latest = self.checked_at.max(self.attempted_at);
        if self
            .observed_change_at
            .is_some_and(|observed| latest.is_none_or(|latest| observed > latest))
        {
            return failed_retry.max(deferred);
        }
        fresh_until.max(failed_retry).max(deferred)
    }
}

fn deferred_until(library: &str) -> HashMap<String, i64> {
    let deferred = DEFERRED_UNTIL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    deferred
        .as_ref()
        .map(|all| {
            all.iter()
                .filter(|((owner, _), _)| owner == library)
                .map(|((_, port), until)| (port.clone(), *until))
                .collect()
        })
        .unwrap_or_default()
}

fn record_deferrals(library: &str, now: i64, results: &[(String, Result<UpdateCheck>)]) {
    let mut deferred = DEFERRED_UNTIL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let deferred = deferred.get_or_insert_with(HashMap::new);
    deferred.retain(|_, until| *until > now);
    for (port_id, result) in results {
        let key = (library.to_owned(), port_id.clone());
        match result {
            Err(error) => {
                if let Some(deferral) = error.update_check_deferral() {
                    let until = deferral
                        .resets_at
                        .filter(|at| *at > now)
                        .unwrap_or(now.saturating_add(ESTIMATED_DEFERRAL_SECONDS));
                    deferred.insert(key, until);
                } else if reached_no_verdict(error) {
                    // The durable history does not record these, so space them here
                    // like a failed check; otherwise the game would stay due at once.
                    deferred.insert(
                        key,
                        now.saturating_add(AUTOMATIC_UPDATE_CHECK_RETRY_SECONDS),
                    );
                } else {
                    deferred.remove(&key);
                }
            }
            Ok(_) => {
                deferred.remove(&key);
            }
        }
    }
}

/// A failure that is neither a verdict nor a provider throttle: a listing cut short
/// for another reason, or a check Portcove stopped. The durable attempt history
/// skips these (`update_check_attempted_at`).
fn reached_no_verdict(error: &crate::PortcoveError) -> bool {
    matches!(
        error.presentation().presentation_key.as_str(),
        "inventory_incomplete" | "operation_interrupted"
    )
}

fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

impl PortcoveService {
    /// Installed games Portcove manages and would check: those with an active
    /// managed installation whose current definition still offers a managed
    /// update. Externally registered and user-prepared games have no Portcove
    /// replacement owner and are never checked here; neither is a retained managed
    /// installation whose route has since moved to registration, which status
    /// already reports as an update route that is not offered.
    fn installed_update_check_targets(&self) -> Result<Vec<String>> {
        Ok(self
            .statuses()?
            .into_iter()
            .filter(|status| status.active.is_some() && self.offers_managed_update(status))
            .map(|status| status.port_id)
            .collect())
    }

    /// Whether the current definition still offers a managed update for this
    /// installation. An unknown port stays checkable so its check reports why.
    fn offers_managed_update(&self, status: &crate::PortStatus) -> bool {
        self.catalog().port(&status.port_id).map_or(true, |port| {
            port.release.provider != crate::ReleaseSource::UserPrepared
        })
    }

    /// The player's own check of every installed game. It waits for a scheduled
    /// check that is already running and then runs, so both share one path.
    pub async fn check_installed_updates(&self) -> Result<Vec<(String, Result<UpdateCheck>)>> {
        let _guard = CHECK_GUARD.lock().await;
        let installed = self.installed_update_check_targets()?;
        let results = self.check_updates(installed).await?;
        record_deferrals(&self.library().identity()?, now(), &results);
        Ok(results)
    }

    /// One scheduled check: skipped without I/O while the player has turned
    /// automatic checks off or another check runs; otherwise checks the installed
    /// games that are due, never-checked and longest-unchecked first (the order
    /// `check_updates` already keeps). Results are recorded exactly as a player's
    /// check records them; nothing is downloaded or installed.
    ///
    /// `allowance` reads the GitHub allowance that remains, if the caller can. Core
    /// asks only while holding the check guard and only when a due game reads
    /// GitHub. A scheduled check spends at most half of what remains (by Core's
    /// local request forecast), so the player's own checks and installs keep the
    /// rest; games that do not fit stay due and go first after the reset.
    /// Installations Core would refuse to check (a pending setup, or an external
    /// folder beside the managed one) are left to the player's own check.
    pub async fn check_installed_updates_automatically<Allowance>(
        &self,
        preferences: &crate::HostPreferenceStore,
        trigger: AutomaticUpdateCheckTrigger,
        allowance: impl FnOnce() -> Allowance,
    ) -> Result<AutomaticUpdateCheck>
    where
        Allowance: std::future::Future<Output = Option<AutomaticCheckAllowance>>,
    {
        if !preferences.automatic_installed_update_checks()? {
            return Ok(AutomaticUpdateCheck {
                outcome: AutomaticUpdateCheckOutcome::TurnedOff,
                results: Vec::new(),
                next_due_at: None,
            });
        }
        let Ok(_guard) = CHECK_GUARD.try_lock() else {
            return Ok(AutomaticUpdateCheck {
                outcome: AutomaticUpdateCheckOutcome::AlreadyRunning,
                results: Vec::new(),
                next_due_at: None,
            });
        };
        let library = self.library().identity()?;
        let installed = self
            .statuses()?
            .into_iter()
            .filter(|status| {
                status.active.is_some()
                    && status.external_runtime.is_none()
                    && self.offers_managed_update(status)
                    && self.require_no_pending_setup(&status.port_id).is_ok()
            })
            .collect::<Vec<_>>();
        let started = now();
        let facts = self.due_facts(&library, &installed)?;
        let mut due = installed
            .iter()
            .zip(&facts)
            .filter(|(_, facts)| facts.due_at(trigger) <= started)
            .map(|(status, facts)| {
                (
                    status.port_id.clone(),
                    facts.checked_at.max(facts.attempted_at),
                )
            })
            .collect::<Vec<_>>();
        // The order `check_updates` uses, so the reserve keeps the most overdue games.
        due.sort_by_key(|(_, latest)| *latest);
        let mut due = due
            .into_iter()
            .map(|(port_id, _)| port_id)
            .collect::<Vec<_>>();
        let mut reserve_reset = None;
        let reads_github = due.iter().any(|port_id| {
            self.catalog()
                .port(port_id)
                .is_ok_and(|port| port.release.provider == crate::ReleaseSource::Github)
        });
        let allowance = if reads_github {
            allowance().await
        } else {
            None
        };
        if let Some(allowance) = allowance {
            let spendable = allowance.remaining / 2;
            let due_ref = &due;
            let cost_of = |count: usize| async move {
                Ok(u64::from(
                    self.forecast_update_checks(due_ref[..count].to_vec())
                        .await?
                        .counted_requests,
                ))
            };
            let admitted = admitted_prefix(due.len(), spendable, cost_of).await?;
            if admitted < due.len() {
                due.truncate(admitted);
                // Without a reported reset, look again after the usual throttle wait.
                reserve_reset = Some(
                    allowance
                        .resets_at
                        .unwrap_or(started.saturating_add(ESTIMATED_DEFERRAL_SECONDS)),
                );
            }
        }
        let next_due = |facts: &[DueFacts]| {
            facts
                .iter()
                .map(|facts| facts.due_at(AutomaticUpdateCheckTrigger::Periodic))
                .min()
                .map(|due| reserve_reset.map_or(due, |reset| due.max(reset)))
        };
        if due.is_empty() {
            return Ok(AutomaticUpdateCheck {
                outcome: AutomaticUpdateCheckOutcome::NothingDue,
                results: Vec::new(),
                next_due_at: next_due(&facts),
            });
        }
        let results = self.check_updates(due).await?;
        record_deferrals(&library, now(), &results);
        // Read the history again: this check moved the games it reached a verdict on.
        let facts = self.due_facts(&library, &installed)?;
        Ok(AutomaticUpdateCheck {
            outcome: AutomaticUpdateCheckOutcome::Checked,
            results,
            next_due_at: next_due(&facts),
        })
    }

    fn due_facts(&self, library: &str, installed: &[crate::PortStatus]) -> Result<Vec<DueFacts>> {
        let checked_at = self.library().update_checked_at()?;
        let attempted_at = self.library().update_check_attempted_at()?;
        let deferred = deferred_until(library);
        let now = time::OffsetDateTime::now_utc();
        Ok(installed
            .iter()
            .map(|status| DueFacts {
                checked_at: checked_at.get(&status.port_id).copied(),
                attempted_at: attempted_at.get(&status.port_id).copied(),
                deferred_until: deferred.get(&status.port_id).copied(),
                observed_change_at: self.observed_change_at(status, now),
            })
            .collect())
    }

    /// When a fresh signed observation selected a package for this installation's
    /// channel whose provider digest differs from the installed package. Pins,
    /// saved package choices and anything the observation cannot establish give
    /// `None`, so those games keep their ordinary schedule.
    fn observed_change_at(
        &self,
        status: &crate::PortStatus,
        now: time::OffsetDateTime,
    ) -> Option<i64> {
        if status.exact_release.is_some() || status.exact_release_hold.is_some() {
            return None;
        }
        let active = status.active.as_ref()?;
        if active.channel != status.channel {
            return None;
        }
        // Cheap catalog checks first; the saved-choice check reads the manifest.
        let port = self.catalog().port(&status.port_id).ok()?;
        let platform = crate::Platform::current().ok()?;
        if port.release.provider == crate::ReleaseSource::DirectManifest {
            // The signed definition is the update source: a declared package the
            // installation does not have, and the last check has not seen, is due.
            let declared = port.release.direct.get(&platform)?;
            // The stored snapshot, not the presented one: presentation can hide
            // it, and the statuses may predate the check that just ran.
            let snapshot = self.library().update_snapshot(&status.port_id).ok()?;
            let seen = snapshot.as_ref().is_some_and(|snapshot| {
                snapshot
                    .check
                    .release
                    .asset
                    .sha256
                    .eq_ignore_ascii_case(&declared.sha256)
            });
            return (!declared
                .sha256
                .eq_ignore_ascii_case(&active.artifact.sha256)
                && !seen)
                .then_some(now.unix_timestamp());
        }
        if !matches!(
            port.release.provider,
            crate::ReleaseSource::Github | crate::ReleaseSource::Gitlab
        ) {
            return None;
        }
        let listing = self.catalog().listing(&status.port_id).ok()?;
        listing.upstream_observation.as_ref()?;
        if !matches!(
            Self::saved_package_variant(port, status.channel, platform, status),
            Ok(None)
        ) {
            return None;
        }
        let observed = match port.release.provider {
            crate::ReleaseSource::Gitlab => crate::gitlab::observed_managed_package(
                port,
                listing,
                status.channel,
                platform,
                now,
            ),
            _ => crate::release::observed_managed_package(
                port,
                listing,
                status.channel,
                platform,
                now,
            ),
        }?;
        (!observed
            .sha256
            .eq_ignore_ascii_case(&active.artifact.sha256))
        .then_some(observed.observed_at)
    }
}

/// The provider allowance a caller observed just before a scheduled check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutomaticCheckAllowance {
    pub remaining: u64,
    /// Unix seconds when the allowance is expected to reopen, if reported.
    pub resets_at: Option<i64>,
}

/// The longest prefix of `len` ordered games whose forecast cost fits `spendable`.
/// Costs are non-decreasing in the prefix length, so a binary search asks the
/// local forecast only a logarithmic number of times.
async fn admitted_prefix<Cost>(
    len: usize,
    spendable: u64,
    cost_of: impl Fn(usize) -> Cost,
) -> Result<usize>
where
    Cost: std::future::Future<Output = Result<u64>>,
{
    if cost_of(len).await? <= spendable {
        return Ok(len);
    }
    let (mut fits, mut exceeds) = (0, len);
    while exceeds - fits > 1 {
        let middle = fits + (exceeds - fits) / 2;
        if cost_of(middle).await? <= spendable {
            fits = middle;
        } else {
            exceeds = middle;
        }
    }
    Ok(fits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use AutomaticUpdateCheckTrigger::*;

    const NOW: i64 = 1_800_000_000;
    const HOUR: i64 = 60 * 60;

    fn facts(checked: Option<i64>, attempted: Option<i64>, deferred: Option<i64>) -> DueFacts {
        DueFacts {
            checked_at: checked,
            attempted_at: attempted,
            deferred_until: deferred,
            observed_change_at: None,
        }
    }

    #[test]
    fn a_managed_install_whose_route_moved_to_registration_is_not_checked() {
        let temporary = tempfile::tempdir().unwrap();
        let library = crate::Library::open(temporary.path().join("library")).unwrap();
        let service = PortcoveService::new(library.clone()).unwrap();
        let install = |port_id: &str| crate::InstallRecord {
            id: format!("{port_id}-install"),
            port_id: port_id.into(),
            version: "v1".into(),
            path: library.versions_dir().join(port_id).join("install"),
            channel: crate::ReleaseChannel::Stable,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact: crate::ArtifactIdentity {
                asset_name: "old.zip".into(),
                sha256: "5".repeat(64),
                size: 4,
            },
            manifest_sha256: String::new(),
            selected_executable: std::path::PathBuf::new(),
            runtime: None,
        };
        // BattleShip moved to guided download and registration; Ghostship stays
        // managed. Both have an active managed installation.
        for port_id in ["battleship", "ghostship"] {
            assert!(service.catalog().port(port_id).is_ok());
            library.register_install(&install(port_id), true).unwrap();
        }
        assert_eq!(
            service
                .catalog()
                .port("battleship")
                .unwrap()
                .release
                .provider,
            crate::ReleaseSource::UserPrepared
        );
        let targets = service.installed_update_check_targets().unwrap();
        assert!(targets.iter().any(|id| id == "ghostship"));
        assert!(!targets.iter().any(|id| id == "battleship"));
        let battleship = service.status("battleship").unwrap();
        assert!(battleship.active.is_some());
        assert!(!service.offers_managed_update(&battleship));
        assert!(service.offers_managed_update(&service.status("ghostship").unwrap()));
    }

    #[test]
    fn a_never_checked_game_is_due_immediately() {
        assert!(facts(None, None, None).due_at(Startup) <= NOW);
    }

    #[test]
    fn a_recent_success_is_not_due_until_the_interval_passes() {
        let checked = NOW - HOUR;
        let due = facts(Some(checked), Some(checked), None).due_at(Periodic);
        assert_eq!(due, checked + AUTOMATIC_UPDATE_CHECK_INTERVAL_SECONDS);
        assert!(due > NOW);
        let stale = NOW - AUTOMATIC_UPDATE_CHECK_INTERVAL_SECONDS - 1;
        assert!(facts(Some(stale), Some(stale), None).due_at(Periodic) <= NOW);
    }

    #[test]
    fn a_failed_attempt_waits_for_its_retry_unless_the_network_returned() {
        let stale = NOW - 2 * AUTOMATIC_UPDATE_CHECK_INTERVAL_SECONDS;
        let failed = NOW - 10 * 60;
        let state = facts(Some(stale), Some(failed), None);
        assert_eq!(
            state.due_at(Periodic),
            failed + AUTOMATIC_UPDATE_CHECK_RETRY_SECONDS
        );
        assert!(state.due_at(Reconnected) <= NOW);
        // A never-successful game that keeps failing is spaced the same way.
        assert!(facts(None, Some(failed), None).due_at(Startup) > NOW);
    }

    #[test]
    fn a_throttle_defers_even_after_a_reconnect() {
        let reset = NOW + 20 * 60;
        let state = facts(None, None, Some(reset));
        assert_eq!(state.due_at(Periodic), reset);
        assert_eq!(state.due_at(Reconnected), reset);
    }

    #[test]
    fn an_observed_package_change_makes_a_game_due_now_once() {
        let checked = NOW - HOUR;
        let observed = |at| DueFacts {
            observed_change_at: Some(at),
            ..facts(Some(checked), Some(checked), None)
        };
        // Observed after the last check: due now, despite the four-hour interval.
        assert!(observed(checked + 60).due_at(Periodic) <= NOW);
        // Already covered by a later check: the ordinary interval applies again.
        assert_eq!(
            observed(checked - 60).due_at(Periodic),
            checked + AUTOMATIC_UPDATE_CHECK_INTERVAL_SECONDS
        );
        // A never-checked game was already due; throttles still win.
        let throttled = DueFacts {
            observed_change_at: Some(checked + 60),
            ..facts(Some(checked), Some(checked), Some(NOW + HOUR))
        };
        assert_eq!(throttled.due_at(Reconnected), NOW + HOUR);
    }

    /// The service compares the installed package with the signed observation's
    /// selection only for an ordinary channel-following installation.
    #[test]
    fn an_installation_is_flagged_only_when_the_observed_digest_differs() {
        use crate::release::managed_observation::tests::{DIGEST, at, fixture};
        let now = at("2026-11-28T12:00:00Z");
        let (port, listing, name) = fixture();
        let temporary = tempfile::tempdir().unwrap();
        let library = crate::Library::open(temporary.path().join("library")).unwrap();
        let mut service = PortcoveService::new(library.clone()).unwrap();
        let catalog = service.catalog().with_listing_for_test(listing);
        service.replace_catalog_for_test(catalog);
        let install = |sha256: &str| crate::InstallRecord {
            id: format!("install-{sha256}"),
            port_id: port.id.clone(),
            version: "v1.0.0".into(),
            path: library
                .versions_dir()
                .join(&port.id)
                .join(format!("install-{sha256}")),
            channel: crate::ReleaseChannel::Stable,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact: crate::ArtifactIdentity {
                asset_name: name.clone(),
                sha256: sha256.into(),
                size: 4,
            },
            manifest_sha256: String::new(),
            selected_executable: std::path::PathBuf::new(),
            runtime: None,
        };
        let status = |sha256: &str| {
            library.register_install(&install(sha256), true).unwrap();
            library
                .status(&port.id, crate::ReleaseChannel::Stable)
                .unwrap()
        };
        let older = "2".repeat(64);
        let changed = status(&older);
        assert_eq!(
            service.observed_change_at(&changed, now),
            Some(at("2026-11-28T10:00:00Z").unix_timestamp())
        );
        // The installed bytes are the observed ones: nothing to ask for early.
        let same = status(DIGEST);
        assert_eq!(service.observed_change_at(&same, now), None);
        // A pinned release keeps the ordinary schedule.
        let mut pinned = changed.clone();
        pinned.exact_release = Some(crate::ExactReleaseSelection {
            port_id: port.id.clone(),
            channel: crate::ReleaseChannel::Stable,
            platform: crate::Platform::current().unwrap(),
            version: "v1.0.0".into(),
            filename: name.clone(),
            size: 4,
            sha256: older.clone(),
            identity: crate::ExactReleaseIdentity::Github {
                repository_id: 1,
                release_id: 1,
                asset_id: 1,
                commit_sha1: "0".repeat(40),
            },
        });
        assert_eq!(service.observed_change_at(&pinned, now), None);
    }

    #[test]
    fn an_observed_change_keeps_failed_check_spacing() {
        let failed = NOW - 10 * 60;
        let state = DueFacts {
            observed_change_at: Some(NOW),
            ..facts(Some(NOW - HOUR * 2), Some(failed), None)
        };
        // A change stamped after the failure is still spaced like a failed check.
        assert_eq!(
            state.due_at(Periodic),
            failed + AUTOMATIC_UPDATE_CHECK_RETRY_SECONDS
        );
        assert!(state.due_at(Reconnected) <= NOW);
    }

    /// A direct-manifest definition is its own update source: a declared package
    /// the installation lacks, that the last check has not seen, is due now.
    #[test]
    fn a_changed_direct_manifest_package_is_due_until_checked() {
        let now = time::OffsetDateTime::from_unix_timestamp(NOW).unwrap();
        let temporary = tempfile::tempdir().unwrap();
        let library = crate::Library::open(temporary.path().join("library")).unwrap();
        let service = PortcoveService::new(library.clone()).unwrap();
        let platform = crate::Platform::current().unwrap();
        let Some(port) = service.catalog().ports().iter().find(|port| {
            port.release.provider == crate::ReleaseSource::DirectManifest
                && port.release.direct.contains_key(&platform)
                && port.channels.contains(&crate::ReleaseChannel::Stable)
        }) else {
            // No direct-manifest route for this host platform.
            return;
        };
        let declared = port.release.direct[&platform].clone();
        let install = |sha256: &str| crate::InstallRecord {
            id: format!("install-{}", &sha256[..8]),
            port_id: port.id.clone(),
            version: "old".into(),
            path: library
                .versions_dir()
                .join(&port.id)
                .join(format!("install-{}", &sha256[..8])),
            channel: crate::ReleaseChannel::Stable,
            installed_at: 1,
            verified: true,
            staged: false,
            artifact: crate::ArtifactIdentity {
                asset_name: "old.zip".into(),
                sha256: sha256.into(),
                size: 4,
            },
            manifest_sha256: String::new(),
            selected_executable: std::path::PathBuf::new(),
            runtime: None,
        };
        let status = |sha256: &str| {
            library.register_install(&install(sha256), true).unwrap();
            library
                .status(&port.id, crate::ReleaseChannel::Stable)
                .unwrap()
        };
        let older = status(&"3".repeat(64));
        assert_eq!(service.observed_change_at(&older, now), Some(NOW));
        // A check that already saw the declared package settles it.
        let mut seen = older.clone();
        let mut snapshot_check = crate::UpdateCheck {
            port_id: port.id.clone(),
            channel: crate::ReleaseChannel::Stable,
            installed_version: Some("old".into()),
            installed_artifact: None,
            installed_runtime: None,
            required_runtime: None,
            update_available: true,
            release: crate::ResolvedRelease {
                version: declared.version.clone(),
                channel: crate::ReleaseChannel::Stable,
                published_at: None,
                asset: crate::ReleaseAsset {
                    name: "new.zip".into(),
                    url: declared.url.clone(),
                    sha256: declared.sha256.clone(),
                    size: declared.size,
                },
                uploader_continuity: None,
            },
            exact_release: None,
            channel_latest_version: None,
            upstream_activity: None,
        };
        // The stored snapshot decides, even when presentation hides it.
        library.store_update_snapshot(&snapshot_check).unwrap();
        seen.last_update_check = None;
        assert_eq!(service.observed_change_at(&seen, now), None);
        snapshot_check.release.asset.sha256 = "4".repeat(64);
        library.store_update_snapshot(&snapshot_check).unwrap();
        assert_eq!(service.observed_change_at(&seen, now), Some(NOW));
        // The installed package is the declared one: nothing to bring forward.
        let current = status(&declared.sha256);
        assert_eq!(service.observed_change_at(&current, now), None);
    }

    #[tokio::test]
    async fn the_reserve_admits_the_longest_affordable_prefix() {
        // Two requests per game, with games 3 and 4 sharing one repository.
        let costs = [0_u64, 2, 4, 6, 6, 8, 10];
        let asked = std::cell::RefCell::new(Vec::new());
        let cost_of = |count: usize| {
            asked.borrow_mut().push(count);
            std::future::ready(Ok(costs[count]))
        };
        assert_eq!(admitted_prefix(6, 30, cost_of).await.unwrap(), 6);
        assert_eq!(admitted_prefix(6, 7, cost_of).await.unwrap(), 4);
        assert_eq!(admitted_prefix(6, 1, cost_of).await.unwrap(), 0);
        assert_eq!(admitted_prefix(0, 0, cost_of).await.unwrap(), 0);
        assert!(asked.borrow().len() < 12, "{:?}", asked.borrow());
    }

    #[test]
    fn deferrals_are_recorded_per_library_and_cleared_by_a_verdict() {
        use crate::failure::{FailureProvider, KnownFailureCause};
        let library = "automatic-update-check-test-library";
        let throttled = || {
            crate::PortcoveError::network("limited").with_known_cause(
                KnownFailureCause::ProviderRequest {
                    provider: FailureProvider::Github,
                    status: 403,
                    rate_limited: true,
                    resets_at: Some(NOW + HOUR),
                },
            )
        };
        let unstated = || {
            crate::PortcoveError::network("limited").with_known_cause(
                KnownFailureCause::ProviderRequest {
                    provider: FailureProvider::Github,
                    status: 429,
                    rate_limited: true,
                    resets_at: None,
                },
            )
        };
        record_deferrals(
            library,
            NOW,
            &[
                ("stated".into(), Err(throttled())),
                ("estimated".into(), Err(unstated())),
                (
                    "broken".into(),
                    Err(crate::PortcoveError::network("offline")),
                ),
            ],
        );
        let deferred = deferred_until(library);
        assert_eq!(deferred.get("stated"), Some(&(NOW + HOUR)));
        assert_eq!(
            deferred.get("estimated"),
            Some(&(NOW + ESTIMATED_DEFERRAL_SECONDS))
        );
        assert!(!deferred.contains_key("broken"));
        assert!(!deferred_until("another-library").contains_key("stated"));
        // A later ordinary failure is a verdict, not a throttle: it clears the deferral.
        record_deferrals(
            library,
            NOW + 1,
            &[(
                "stated".into(),
                Err(crate::PortcoveError::network("offline")),
            )],
        );
        assert!(!deferred_until(library).contains_key("stated"));
        // A listing cut short without a throttle reached no verdict either: it is
        // spaced like a failed check instead of staying due at once.
        let cut_short = crate::PortcoveError::network("cut short").with_known_cause(
            KnownFailureCause::InventoryIncomplete {
                provider: FailureProvider::Github,
                inventory: "release history",
                read: 1,
                total: None,
                resets_at: None,
                rate_limit: None,
            },
        );
        assert_eq!(
            cut_short.presentation().presentation_key,
            "inventory_incomplete"
        );
        record_deferrals(library, NOW, &[("partial".into(), Err(cut_short))]);
        assert_eq!(
            deferred_until(library).get("partial"),
            Some(&(NOW + AUTOMATIC_UPDATE_CHECK_RETRY_SECONDS))
        );
        record_deferrals(
            library,
            NOW,
            &[(
                "partial".into(),
                Err(crate::PortcoveError::network("offline")),
            )],
        );
        // Expired deferrals are forgotten.
        record_deferrals(library, NOW + ESTIMATED_DEFERRAL_SECONDS + 1, &[]);
        assert!(deferred_until(library).is_empty());
    }
}
