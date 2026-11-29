//! Advisory recommendation observation memory. Release slots and accepted
//! failures/corrections live in an indexed SQLite file beside the host
//! preferences, so history grows without a whole-library cap and a comparison
//! reads only its own game's rows. The legacy JSON extension is imported once
//! per library by union and left intact for older readers. Unknown versions
//! withhold history rather than reset it. This is not executable/catalog authority.
use super::*;
use crate::game_recommendations::{ComparisonRelease, fingerprint};

const KEY: &str = "recommendation_observations_by_library";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReleaseObservation {
    pub port_id: String,
    pub platform: crate::Platform,
    pub channel: crate::ReleaseChannel,
    /// Relevant definition input, independent of optional quality observations.
    pub definition_id: String,
    /// Last attempted accepted definition, including a failed check. Keep this
    /// separate from the last-good release's definition so failure neither
    /// relabels old bytes nor retries unchanged input on every query.
    #[serde(default)]
    pub attempted_definition_id: Option<String>,
    pub update_input_id: Option<String>,
    pub release: Option<ComparisonRelease>,
    pub last_success_at: Option<u64>,
    pub last_attempt_at: u64,
    pub changed_at: Option<u64>,
    pub failed: bool,
}

impl ReleaseObservation {
    pub(crate) fn key(
        port_id: &str,
        platform: crate::Platform,
        channel: crate::ReleaseChannel,
    ) -> Result<String> {
        fingerprint(&(port_id, platform, channel))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecommendationHistory {
    format_version: u32,
    pub releases: BTreeMap<String, ReleaseObservation>,
    pub regressions: Vec<crate::RecommendationRegression>,
    pub corrections: Vec<crate::RecommendationVerifiedCorrection>,
}

impl Default for RecommendationHistory {
    fn default() -> Self {
        Self {
            format_version: 1,
            releases: BTreeMap::new(),
            regressions: vec![],
            corrections: vec![],
        }
    }
}

pub(crate) struct ReleaseObservationPatch {
    pub key: String,
    pub expected: Option<ReleaseObservation>,
    pub observed: ReleaseObservation,
}

const STORE_VERSION: i64 = 1;
/// Per-row bound; a larger row is refused, never truncated.
const MAX_ROW_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy)]
enum AcceptedKind {
    Regression,
    Correction,
}

impl AcceptedKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Regression => "regression",
            Self::Correction => "correction",
        }
    }
}

impl HostPreferenceStore {
    /// Bound to this preference file, so isolated preference files beside
    /// each other never share history.
    fn recommendation_store_path(&self) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(".recommendations.sqlite3");
        self.path.with_file_name(name)
    }

    /// Opens (creating when `create`) the indexed store. A missing store on a
    /// read is an empty history; a future schema withholds history.
    fn recommendation_store(&self, create: bool) -> Result<Option<rusqlite::Connection>> {
        let path = self.recommendation_store_path();
        crate::path::refuse_symlink_ancestors(&path)?;
        if !create && !path.exists() {
            return Ok(None);
        }
        let unavailable = |_| PortcoveError::state("recommendation history store is unavailable");
        let connection = rusqlite::Connection::open(&path).map_err(unavailable)?;
        connection
            .busy_timeout(std::time::Duration::from_secs(5))
            .map_err(unavailable)?;
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(unavailable)?;
        if version > STORE_VERSION {
            return Err(PortcoveError::state(
                "recommendation history store version is unsupported",
            ));
        }
        if version < STORE_VERSION {
            connection
                .execute_batch(
                    "BEGIN IMMEDIATE;
                     CREATE TABLE IF NOT EXISTS release_observations(
                       library_id TEXT NOT NULL, key TEXT NOT NULL, payload TEXT NOT NULL,
                       PRIMARY KEY(library_id, key)) WITHOUT ROWID;
                     CREATE TABLE IF NOT EXISTS accepted_history(
                       library_id TEXT NOT NULL, kind TEXT NOT NULL, digest TEXT NOT NULL,
                       game_id TEXT NOT NULL, payload TEXT NOT NULL,
                       PRIMARY KEY(library_id, kind, digest)) WITHOUT ROWID;
                     CREATE INDEX IF NOT EXISTS accepted_history_game
                       ON accepted_history(library_id, kind, game_id);
                     CREATE TABLE IF NOT EXISTS imported_libraries(
                       library_id TEXT PRIMARY KEY, legacy_digest TEXT NOT NULL) WITHOUT ROWID;
                     PRAGMA user_version = 1;
                     COMMIT;",
                )
                .map_err(unavailable)?;
        }
        Ok(Some(connection))
    }

    /// Union-imports the legacy JSON extension whenever its content differs
    /// from the last imported digest, so an older app's later accepted failure
    /// is never lost. An unreadable or future legacy record is not recorded as
    /// imported and withholds history.
    fn import_legacy_history(
        &self,
        connection: &mut rusqlite::Connection,
        library_id: &str,
    ) -> Result<()> {
        let unavailable = |_| PortcoveError::state("recommendation history store is unavailable");
        let preferences = self.load()?;
        let libraries = history_libraries(&preferences)?;
        let raw = libraries.get(library_id);
        let digest = fingerprint(&raw)?;
        let imported: Option<String> = connection
            .query_row(
                "SELECT legacy_digest FROM imported_libraries WHERE library_id = ?1",
                [library_id],
                |row| row.get(0),
            )
            .map(Some)
            .or_else(|error| match error {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                other => Err(other),
            })
            .map_err(unavailable)?;
        if imported.as_deref() == Some(digest.as_str()) {
            return Ok(());
        }
        let legacy = history_record(raw)?;
        let transaction = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        for (key, observation) in &legacy.releases {
            transaction
                .execute(
                    "INSERT OR IGNORE INTO release_observations VALUES (?1, ?2, ?3)",
                    (library_id, key, row_payload(observation)?),
                )
                .map_err(unavailable)?;
        }
        insert_accepted(
            &transaction,
            library_id,
            &legacy.regressions,
            &legacy.corrections,
        )?;
        transaction
            .execute(
                "INSERT OR REPLACE INTO imported_libraries VALUES (?1, ?2)",
                (library_id, &digest),
            )
            .map_err(unavailable)?;
        transaction.commit().map_err(unavailable)
    }

    /// Complete history for one library (tests).
    #[cfg(test)]
    pub(crate) fn recommendation_history(&self, library_id: &str) -> Result<RecommendationHistory> {
        self.read_history(library_id, None)
    }

    /// Targeted projection: only the requested release slots and the accepted
    /// failures/corrections for this game. Rows of other games, however many or
    /// however malformed, are not read.
    pub(crate) fn recommendation_history_for(
        &self,
        library_id: &str,
        keys: &[String],
        game_id: Option<&str>,
    ) -> Result<RecommendationHistory> {
        self.read_history(library_id, Some((keys, game_id)))
    }

    fn read_history(
        &self,
        library_id: &str,
        scope: Option<(&[String], Option<&str>)>,
    ) -> Result<RecommendationHistory> {
        validate_favorite_library_id(library_id)?;
        let Some(mut connection) = self.recommendation_store(false)? else {
            // Nothing indexed yet: the legacy record is still authoritative.
            let preferences = self.load()?;
            let record = history_record(history_libraries(&preferences)?.get(library_id))?;
            return Ok(match scope {
                None => record,
                Some((keys, game_id)) => project(record, keys, game_id),
            });
        };
        {
            let _lock = self.lock()?;
            self.import_legacy_history(&mut connection, library_id)?;
        }
        // One read transaction, so a concurrent commit cannot mix snapshots.
        let transaction = connection
            .transaction()
            .map_err(|_| PortcoveError::state("recommendation history store is unavailable"))?;
        read_rows(&transaction, library_id, scope)
    }

    /// Accepted failures/corrections are a union, never latest-collection replacement.
    /// Concurrent collection only replaces a release slot it actually observed; a
    /// later writer cannot overwrite an unseen newer answer. The returned targeted
    /// readback is the only history the caller may use for the resulting assessment.
    pub(crate) fn retain_recommendation_observations(
        &self,
        library_id: &str,
        releases: Vec<ReleaseObservationPatch>,
        regressions: &[crate::RecommendationRegression],
        corrections: &[crate::RecommendationVerifiedCorrection],
        keys: &[String],
        game_id: Option<&str>,
    ) -> Result<RecommendationHistory> {
        validate_favorite_library_id(library_id)?;
        let scope = Some((keys, game_id));
        if releases.is_empty() && regressions.is_empty() && corrections.is_empty() {
            return self.read_history(library_id, scope);
        }
        let unavailable = |_| PortcoveError::state("recommendation history store is unavailable");
        let _lock = self.lock()?;
        let mut connection = self
            .recommendation_store(true)?
            .ok_or_else(|| PortcoveError::state("recommendation history store is unavailable"))?;
        self.import_legacy_history(&mut connection, library_id)?;
        let transaction = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        for patch in releases {
            if !valid_observation(&patch.key, &patch.observed) {
                return Err(PortcoveError::state(
                    "recommendation observation is invalid",
                ));
            }
            let stored: Option<String> = transaction
                .query_row(
                    "SELECT payload FROM release_observations WHERE library_id = ?1 AND key = ?2",
                    (library_id, &patch.key),
                    |row| row.get(0),
                )
                .map(Some)
                .or_else(|error| match error {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(other),
                })
                .map_err(unavailable)?;
            let current = stored
                .map(|payload| decode_observation(&patch.key, &payload))
                .transpose()?;
            if current == patch.expected {
                transaction
                    .execute(
                        "INSERT OR REPLACE INTO release_observations VALUES (?1, ?2, ?3)",
                        (library_id, &patch.key, row_payload(&patch.observed)?),
                    )
                    .map_err(unavailable)?;
            }
        }
        insert_accepted(&transaction, library_id, regressions, corrections)?;
        let record = read_rows(&transaction, library_id, scope)?;
        transaction.commit().map_err(unavailable)?;
        Ok(record)
    }
}

fn row_payload<T: Serialize>(value: &T) -> Result<String> {
    let payload = serde_json::to_string(value)?;
    if payload.len() > MAX_ROW_BYTES {
        return Err(PortcoveError::state(
            "recommendation history row is too large",
        ));
    }
    Ok(payload)
}

fn decode_observation(key: &str, payload: &str) -> Result<ReleaseObservation> {
    serde_json::from_str::<ReleaseObservation>(payload)
        .ok()
        .filter(|observation| payload.len() <= MAX_ROW_BYTES && valid_observation(key, observation))
        .ok_or_else(|| PortcoveError::state("recommendation history data is unavailable"))
}

fn accepted_digest<T: Serialize>(value: &T) -> Result<String> {
    fingerprint(value)
}

fn insert_accepted(
    connection: &rusqlite::Connection,
    library_id: &str,
    regressions: &[crate::RecommendationRegression],
    corrections: &[crate::RecommendationVerifiedCorrection],
) -> Result<()> {
    let unavailable = |_| PortcoveError::state("recommendation history store is unavailable");
    let rows = regressions
        .iter()
        .map(|value| {
            Ok((
                AcceptedKind::Regression,
                accepted_digest(value)?,
                value.affected_scope.game_id.clone(),
                row_payload(value)?,
            ))
        })
        .chain(corrections.iter().map(|value| {
            Ok((
                AcceptedKind::Correction,
                accepted_digest(value)?,
                value.scope.game_id.clone(),
                row_payload(value)?,
            ))
        }))
        .collect::<Result<Vec<_>>>()?;
    for (kind, digest, game_id, payload) in rows {
        connection
            .execute(
                "INSERT OR IGNORE INTO accepted_history VALUES (?1, ?2, ?3, ?4, ?5)",
                (library_id, kind.as_str(), digest, game_id, payload),
            )
            .map_err(unavailable)?;
    }
    Ok(())
}

fn read_rows(
    connection: &rusqlite::Connection,
    library_id: &str,
    scope: Option<(&[String], Option<&str>)>,
) -> Result<RecommendationHistory> {
    let unavailable = |_| PortcoveError::state("recommendation history store is unavailable");
    let mut record = RecommendationHistory::default();
    let mut read_slot = |key: &str, payload: String| -> Result<()> {
        record
            .releases
            .insert(key.to_owned(), decode_observation(key, &payload)?);
        Ok(())
    };
    match scope {
        Some((keys, _)) => {
            let mut statement = connection
                .prepare_cached(
                    "SELECT payload FROM release_observations WHERE library_id = ?1 AND key = ?2",
                )
                .map_err(unavailable)?;
            for key in keys {
                let payload: Option<String> = statement
                    .query_row((library_id, key), |row| row.get(0))
                    .map(Some)
                    .or_else(|error| match error {
                        rusqlite::Error::QueryReturnedNoRows => Ok(None),
                        other => Err(other),
                    })
                    .map_err(unavailable)?;
                if let Some(payload) = payload {
                    read_slot(key, payload)?;
                }
            }
        }
        None => {
            let mut statement = connection
                .prepare("SELECT key, payload FROM release_observations WHERE library_id = ?1")
                .map_err(unavailable)?;
            let rows = statement
                .query_map([library_id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get(1)?))
                })
                .map_err(unavailable)?
                .collect::<rusqlite::Result<Vec<(String, String)>>>()
                .map_err(unavailable)?;
            for (key, payload) in rows {
                read_slot(&key, payload)?;
            }
        }
    }
    let game = scope.map(|(_, game)| game);
    // A comparison without a game relationship has no accepted game history.
    if game != Some(None) {
        let (sql, parameters): (&str, Vec<String>) = match game.flatten() {
            Some(game_id) => (
                "SELECT kind, payload FROM accepted_history WHERE library_id = ?1 AND game_id = ?2",
                vec![library_id.to_owned(), game_id.to_owned()],
            ),
            None => (
                "SELECT kind, payload FROM accepted_history WHERE library_id = ?1",
                vec![library_id.to_owned()],
            ),
        };
        let mut statement = connection.prepare(sql).map_err(unavailable)?;
        let rows = statement
            .query_map(rusqlite::params_from_iter(parameters), |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(unavailable)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(unavailable)?;
        let invalid = || PortcoveError::state("recommendation history data is unavailable");
        for (kind, payload) in rows {
            match kind.as_str() {
                "regression" => record
                    .regressions
                    .push(serde_json::from_str(&payload).map_err(|_| invalid())?),
                "correction" => record
                    .corrections
                    .push(serde_json::from_str(&payload).map_err(|_| invalid())?),
                _ => return Err(invalid()),
            }
        }
    }
    record.regressions.sort();
    record.regressions.dedup();
    record
        .corrections
        .sort_by_cached_key(|correction| serde_json::to_string(correction).unwrap_or_default());
    record.corrections.dedup();
    Ok(record)
}

fn project(
    mut record: RecommendationHistory,
    keys: &[String],
    game_id: Option<&str>,
) -> RecommendationHistory {
    record.releases.retain(|key, _| keys.contains(key));
    record
        .regressions
        .retain(|value| Some(value.affected_scope.game_id.as_str()) == game_id);
    record
        .corrections
        .retain(|value| Some(value.scope.game_id.as_str()) == game_id);
    record
}

fn history_libraries(preferences: &HostPreferences) -> Result<BTreeMap<String, serde_json::Value>> {
    preferences.extensions.get(KEY).map_or_else(
        || Ok(BTreeMap::new()),
        |value| {
            serde_json::from_value(value.clone())
                .map_err(|_| PortcoveError::state("recommendation history is unavailable"))
        },
    )
}

fn history_record(value: Option<&serde_json::Value>) -> Result<RecommendationHistory> {
    let record: RecommendationHistory = value.map_or_else(
        || Ok(RecommendationHistory::default()),
        |value| {
            serde_json::from_value(value.clone()).map_err(|_| {
                PortcoveError::state("recommendation history version or data is unavailable")
            })
        },
    )?;
    // Legacy JSON readers bounded these records; the indexed store does not.
    if record.format_version != 1
        || record
            .releases
            .iter()
            .any(|(key, observation)| !valid_observation(key, observation))
    {
        return Err(PortcoveError::state(
            "recommendation history version or data is unavailable",
        ));
    }
    Ok(record)
}

fn valid_observation(key: &str, observation: &ReleaseObservation) -> bool {
    ReleaseObservation::key(
        &observation.port_id,
        observation.platform,
        observation.channel,
    )
    .is_ok_and(|expected| expected == key)
        && crate::game_recommendations::digest_valid(&observation.definition_id)
        && observation
            .attempted_definition_id
            .as_ref()
            .is_none_or(|id| crate::game_recommendations::digest_valid(id))
        && observation
            .release
            .as_ref()
            .is_none_or(|release| release.valid())
        && observation
            .last_success_at
            .is_none_or(|time| time <= observation.last_attempt_at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_read_and_unchanged_union_do_not_create_preferences() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("preferences.json");
        let store = HostPreferenceStore::new(path.clone()).unwrap();
        let id = crate::Library::open(tmp.path().join("library"))
            .unwrap()
            .identity()
            .unwrap();
        assert_eq!(
            store.recommendation_history(&id).unwrap(),
            RecommendationHistory::default()
        );
        assert_eq!(
            store
                .retain_recommendation_observations(&id, vec![], &[], &[], &[], None)
                .unwrap(),
            RecommendationHistory::default()
        );
        assert!(!path.exists());
    }

    #[test]
    fn a_future_extension_is_preserved_and_cannot_be_reset_by_collection() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("preferences.json");
        let store = HostPreferenceStore::new(path.clone()).unwrap();
        let id = crate::Library::open(tmp.path().join("library"))
            .unwrap()
            .identity()
            .unwrap();
        let bytes = serde_json::to_vec(&serde_json::json!({
            "format_version": 1, "library_root": null,
            KEY: {id.clone(): {"format_version": 7, "accepted_failures": ["preserve-me"]}}
        }))
        .unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(store.recommendation_history(&id).is_err());
        assert!(
            store
                .retain_recommendation_observations(&id, vec![], &[], &[], &[], None)
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    fn regression(game: &str, index: usize) -> crate::RecommendationRegression {
        serde_json::from_value(serde_json::json!({
            "id": format!("{game}-failure-{index}"),
            "affected_scope": {
                "game_id": game, "edition_id": "us", "port_id": format!("{game}-port"),
                "release_id": "r1", "artifact_id": "a".repeat(64), "platform": "windows-x86-64",
                "environment_id": "lab-1", "source_profile_id": "rom", "route_id": "managed"
            },
            "dimension": "gameplay", "observed_at": 10 + index as u64,
            "source": "https://example.com/report", "explanation": "Accepted failure."
        }))
        .unwrap()
    }

    fn slot(index: usize) -> (String, ReleaseObservation) {
        let observation = ReleaseObservation {
            port_id: format!("port-{index}"),
            platform: crate::Platform::WindowsX86_64,
            channel: crate::ReleaseChannel::Stable,
            definition_id: "b".repeat(64),
            attempted_definition_id: None,
            update_input_id: None,
            release: None,
            last_success_at: None,
            last_attempt_at: 5,
            changed_at: None,
            failed: false,
        };
        let key = ReleaseObservation::key(
            &observation.port_id,
            observation.platform,
            observation.channel,
        )
        .unwrap();
        (key, observation)
    }

    #[test]
    fn indexed_history_exceeds_legacy_limits_without_evicting_failures() {
        let tmp = tempfile::tempdir().unwrap();
        let store = HostPreferenceStore::new(tmp.path().join("preferences.json")).unwrap();
        let id = crate::Library::open(tmp.path().join("library"))
            .unwrap()
            .identity()
            .unwrap();
        // Far beyond the former 64 release slots and 128 accepted failures.
        for batch in 0..5 {
            let patches = (batch * 40..batch * 40 + 40)
                .map(|index| {
                    let (key, observed) = slot(index);
                    ReleaseObservationPatch {
                        key,
                        expected: None,
                        observed,
                    }
                })
                .collect();
            let failures = (batch * 40..batch * 40 + 40)
                .map(|index| regression(if index % 2 == 0 { "game-a" } else { "game-b" }, index))
                .collect::<Vec<_>>();
            store
                .retain_recommendation_observations(&id, patches, &failures, &[], &[], None)
                .unwrap();
        }
        let all = store.recommendation_history(&id).unwrap();
        assert_eq!(all.releases.len(), 200);
        assert_eq!(all.regressions.len(), 200);
        // A comparison reads only its own slots and game.
        let keys = vec![slot(3).0, slot(150).0];
        let targeted = store
            .recommendation_history_for(&id, &keys, Some("game-a"))
            .unwrap();
        assert_eq!(targeted.releases.len(), 2);
        assert_eq!(targeted.regressions.len(), 100);
        assert!(
            targeted
                .regressions
                .iter()
                .all(|value| value.affected_scope.game_id == "game-a")
        );
        // Compare-and-swap: a writer that did not see the stored slot cannot replace it.
        let (key, mut stale) = slot(3);
        stale.last_attempt_at = 1;
        let readback = store
            .retain_recommendation_observations(
                &id,
                vec![ReleaseObservationPatch {
                    key: key.clone(),
                    expected: None,
                    observed: stale,
                }],
                &[],
                &[],
                std::slice::from_ref(&key),
                None,
            )
            .unwrap();
        assert_eq!(readback.releases[&key].last_attempt_at, 5);
    }

    #[test]
    fn legacy_json_history_is_imported_by_union_and_left_for_older_readers() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("preferences.json");
        let store = HostPreferenceStore::new(path.clone()).unwrap();
        let id = crate::Library::open(tmp.path().join("library"))
            .unwrap()
            .identity()
            .unwrap();
        let (key, observed) = slot(1);
        let legacy = RecommendationHistory {
            format_version: 1,
            releases: BTreeMap::from([(key.clone(), observed)]),
            regressions: vec![regression("game-a", 1)],
            corrections: vec![],
        };
        let bytes = serde_json::to_vec(&serde_json::json!({
            "format_version": 1, "library_root": null,
            KEY: {id.clone(): legacy}
        }))
        .unwrap();
        fs::write(&path, &bytes).unwrap();
        // Before any indexed write, the legacy record is read as-is.
        assert_eq!(
            store.recommendation_history(&id).unwrap().regressions.len(),
            1
        );
        let readback = store
            .retain_recommendation_observations(
                &id,
                vec![],
                &[regression("game-a", 2)],
                &[],
                std::slice::from_ref(&key),
                Some("game-a"),
            )
            .unwrap();
        assert_eq!(readback.regressions.len(), 2);
        assert!(readback.releases.contains_key(&key));
        assert_eq!(fs::read(&path).unwrap(), bytes);
        // A repeated import is idempotent.
        assert_eq!(
            store.recommendation_history(&id).unwrap().regressions.len(),
            2
        );
    }

    #[test]
    fn a_malformed_row_of_another_game_does_not_withhold_this_history() {
        let tmp = tempfile::tempdir().unwrap();
        let store = HostPreferenceStore::new(tmp.path().join("preferences.json")).unwrap();
        let id = crate::Library::open(tmp.path().join("library"))
            .unwrap()
            .identity()
            .unwrap();
        store
            .retain_recommendation_observations(
                &id,
                vec![],
                &[regression("game-a", 1)],
                &[],
                &[],
                Some("game-a"),
            )
            .unwrap();
        let connection = store.recommendation_store(false).unwrap().unwrap();
        connection
            .execute(
                "INSERT INTO accepted_history VALUES (?1, 'regression', 'x', 'game-b', '{')",
                [&id],
            )
            .unwrap();
        drop(connection);
        assert_eq!(
            store
                .recommendation_history_for(&id, &[], Some("game-a"))
                .unwrap()
                .regressions
                .len(),
            1
        );
        assert!(
            store
                .recommendation_history_for(&id, &[], Some("game-b"))
                .is_err()
        );
    }

    #[test]
    fn an_older_apps_later_legacy_failure_is_imported_again() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("preferences.json");
        let store = HostPreferenceStore::new(path.clone()).unwrap();
        let id = crate::Library::open(tmp.path().join("library"))
            .unwrap()
            .identity()
            .unwrap();
        let write_legacy = |regressions: Vec<crate::RecommendationRegression>| {
            let legacy = RecommendationHistory {
                format_version: 1,
                releases: BTreeMap::new(),
                regressions,
                corrections: vec![],
            };
            fs::write(
                &path,
                serde_json::to_vec(&serde_json::json!({
                    "format_version": 1, "library_root": null, KEY: {id.clone(): legacy}
                }))
                .unwrap(),
            )
            .unwrap();
        };
        write_legacy(vec![regression("game-a", 1)]);
        store
            .retain_recommendation_observations(
                &id,
                vec![],
                &[regression("game-a", 2)],
                &[],
                &[],
                Some("game-a"),
            )
            .unwrap();
        // A downgraded app later accepts another failure in the legacy record.
        write_legacy(vec![regression("game-a", 1), regression("game-a", 3)]);
        let history = store
            .recommendation_history_for(&id, &[], Some("game-a"))
            .unwrap();
        assert_eq!(history.regressions.len(), 3);
    }

    #[test]
    fn future_legacy_or_store_versions_withhold_history_without_marking_import() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("preferences.json");
        let store = HostPreferenceStore::new(path.clone()).unwrap();
        let library = |name: &str| {
            crate::Library::open(tmp.path().join(name))
                .unwrap()
                .identity()
                .unwrap()
        };
        let (first, second) = (library("one"), library("two"));
        store
            .retain_recommendation_observations(
                &first,
                vec![],
                &[regression("game-a", 1)],
                &[],
                &[],
                Some("game-a"),
            )
            .unwrap();
        fs::write(
            &path,
            serde_json::to_vec(&serde_json::json!({
                "format_version": 1, "library_root": null,
                KEY: {second.clone(): {"format_version": 7, "accepted_failures": ["keep"]}}
            }))
            .unwrap(),
        )
        .unwrap();
        assert!(
            store
                .recommendation_history_for(&second, &[], Some("game-a"))
                .is_err()
        );
        assert!(
            store
                .retain_recommendation_observations(
                    &second,
                    vec![],
                    &[regression("game-a", 2)],
                    &[],
                    &[],
                    Some("game-a")
                )
                .is_err()
        );
        let connection = store.recommendation_store(false).unwrap().unwrap();
        let marked: i64 = connection
            .query_row(
                "SELECT count(*) FROM imported_libraries WHERE library_id = ?1",
                [&second],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(marked, 0);
        // A comparison without a game relationship reads no accepted history.
        assert!(
            store
                .recommendation_history_for(&first, &[], None)
                .unwrap()
                .regressions
                .is_empty()
        );
        connection
            .execute_batch("PRAGMA user_version = 2;")
            .unwrap();
        drop(connection);
        assert!(
            store
                .recommendation_history_for(&first, &[], Some("game-a"))
                .is_err()
        );
    }
}
