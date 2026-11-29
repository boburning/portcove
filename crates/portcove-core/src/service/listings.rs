//! Descriptive directory and actual Library membership without operational definitions.
use super::*;
use crate::{PortListing, acquisition_restriction::EffectiveRestrictions};

mod recommendations;

impl PortcoveService {
    /// Read-only OS handoff eligibility from the same bounded display projection as the workspace.
    pub fn is_reviewed_resource_url(&self, url: &str) -> Result<bool> {
        if url.len() > 4096
            || url.trim() != url
            || url.chars().any(char::is_control)
            || !reqwest::Url::parse(url).is_ok_and(|parsed| {
                parsed.scheme() == "https"
                    && parsed.host_str().is_some()
                    && parsed.username().is_empty()
                    && parsed.password().is_none()
            })
        {
            return Ok(false);
        }
        if url == crate::STEAMGRIDDB_KEY_PREFERENCES_URL
            || crate::is_official_download_page(url)
            || self.is_stored_steamgriddb_credit(url)?
        {
            return Ok(true);
        }
        // Retain strict project/artwork links even if a separate directory corrects its own display.
        if self.catalog.ports().iter().any(|port| {
            port.project_url == url
                || release_page_url(port, url)
                || repository_updates_url(&port.project_url).as_deref() == Some(url)
                || crate::game_recommendations::normalize(port, u64::MAX)
                    .evidence
                    .iter()
                    .any(|record| record.source == url)
                || port
                    .presentation
                    .as_ref()
                    .and_then(|presentation| presentation.artwork.as_ref())
                    .is_some_and(|artwork| {
                        url == format!("https://www.igdb.com/games/{}", artwork.game_slug)
                    })
        }) || self
            .catalog
            .listings()
            .iter()
            .any(|listing| listing_resource_url(listing, url))
        {
            return Ok(true);
        }
        let projected = self
            .catalog_with_registered_listings(self.catalog.clone(), &self.library.connection()?)?;
        Ok(projected
            .listings()
            .iter()
            .any(|listing| listing_resource_url(listing, url)))
    }

    /// A SteamGridDB credit link opens only when it is exactly the page Core
    /// derives from an attribution stored in this library.
    fn is_stored_steamgriddb_credit(&self, url: &str) -> Result<bool> {
        let Some(id) = url
            .strip_prefix("https://www.steamgriddb.com/grid/")
            .or_else(|| url.strip_prefix("https://www.steamgriddb.com/hero/"))
            .or_else(|| url.strip_prefix("https://www.steamgriddb.com/logo/"))
            .and_then(|id| id.parse::<u64>().ok())
            .filter(|id| *id > 0)
        else {
            return Ok(false);
        };
        let connection = self.library.connection()?;
        Ok(crate::artwork_store::provider_image_attributions(
            &connection,
            crate::ArtworkProvider::Steamgriddb,
            id,
        )?
        .iter()
        .any(|attribution| crate::steamgriddb_credit_url(attribution) == url))
    }

    pub fn listing_status(&self, port_id: &str) -> Result<crate::PortListingStatus> {
        let catalog = self.catalog_for_installed_fallback(port_id)?;
        let listing = catalog.listing(port_id)?;
        let status = self.status(port_id)?;
        let owned = self
            .library
            .all_installs()?
            .iter()
            .any(|install| install.port_id == port_id);
        let launching = self
            .library
            .launch_sessions()?
            .iter()
            .any(|session| session.port_id == port_id && session.outcome.is_none());
        let restrictions = EffectiveRestrictions::of(&self.catalog, port_id);
        let mut projected = Self::assess_listing_status(status, owned, launching, &restrictions);
        if projected
            .status
            .external_runtime
            .as_ref()
            .is_some_and(|record| record.user_selected.is_some())
        {
            let connection = self.library.connection()?;
            projected.canonical_port_id =
                Self::unoccupied_personal_listing_match(&self.catalog, &connection, listing)?
                    .map(|canonical| canonical.id.clone());
        }
        projected.library_membership = self
            .library
            .library_memberships()?
            .into_iter()
            .find(|member| member.port_id == port_id);
        let pending = self.pending_setups()?;
        if let Some(report) = projected.capabilities.as_mut() {
            let pending = pending.iter().find(|p| p.port_id == port_id);
            report.add_setup_context(
                listing,
                pending,
                pending.and_then(|record| self.pending_setup_presentation(record)),
            );
        }
        Ok(projected)
    }

    pub fn listing_statuses(&self) -> Result<Vec<crate::PortListingStatus>> {
        let catalog = self
            .catalog_with_registered_listings(self.catalog.clone(), &self.library.connection()?)?;
        let strict = self.statuses()?;
        let ports = catalog
            .listings()
            .iter()
            .map(|listing| (listing.id.clone(), ReleaseChannel::Stable))
            .collect::<Vec<_>>();
        let raw = self.library.statuses_with_metrics(&ports)?.0;
        self.listing_statuses_from(&catalog, &strict, raw, &self.pending_setups()?)
    }

    pub(super) fn catalog_with_registered_listings(
        &self,
        catalog: Catalog,
        connection: &rusqlite::Connection,
    ) -> Result<Catalog> {
        let mut document = catalog.listing_document().clone();
        let mut associated = std::collections::BTreeMap::new();
        // Reading retired registrations is a request-wide aggregate.
        let mut budget = crate::library::MAX_RETAINED_REGISTRATION_BYTES;
        for id in Library::external_runtime_port_ids_from(connection)? {
            if document.listings.iter().any(|listing| listing.id == id) {
                continue;
            }
            let Some((record, retained)) =
                Library::external_runtime_with_port_bounded_from(connection, &id, &mut budget)?
            else {
                continue;
            };
            // Retaining display identity preserves the user's Library entry;
            // it does not restore a retired managed installation definition.
            let listing = retained.listing(&id)?.clone();
            if record.user_selected.is_some() {
                let (projected, canonical) =
                    Self::personal_listing_projection(&catalog, connection, listing)?;
                if let Some(canonical) = canonical {
                    associated.insert(id, canonical);
                }
                document.listings.push(projected);
            } else {
                document.listings.push(listing);
            }
        }
        for pending in Self::pending_setups_from(connection)? {
            if !document
                .listings
                .iter()
                .any(|listing| listing.id == pending.port_id)
            {
                document.listings.push(pending.listing);
            }
        }
        let mut projected = catalog.with_projected_listing_document(document)?;
        projected.personal_canonical_ports = std::sync::Arc::new(associated);
        Ok(projected)
    }

    pub(crate) fn personal_listing_projection(
        catalog: &Catalog,
        connection: &rusqlite::Connection,
        mut retained: PortListing,
    ) -> Result<(PortListing, Option<String>)> {
        let Some(canonical) =
            Self::unoccupied_personal_listing_match(catalog, connection, &retained)?
        else {
            return Ok((retained, None));
        };
        // The registration remains the owner of its local operation key.
        retained.name.clone_from(&canonical.name);
        retained.summary.clone_from(&canonical.summary);
        retained.project_url.clone_from(&canonical.project_url);
        retained
            .original_game_title
            .clone_from(&canonical.original_game_title);
        retained.variant_label.clone_from(&canonical.variant_label);
        retained.original_game.clone_from(&canonical.original_game);
        if let Some(game) = &mut retained.original_game {
            for edition in &mut game.source_editions {
                edition.verified_sources.clear();
            }
        }
        retained.media.clone_from(&canonical.media);
        for asset in &mut retained.media {
            if let crate::CatalogMediaSubject::Port { port_id } = &mut asset.subject {
                port_id.clone_from(&retained.id);
            }
        }
        crate::catalog_media::validate_catalog_media(
            &retained.id,
            retained.original_game.as_ref(),
            &retained.media,
        )?;
        retained.issue_number = canonical.issue_number;
        retained.artwork = catalog.automatic_cover(canonical).cloned();
        retained
            .collection_covers
            .clone_from(&canonical.collection_covers);
        Ok((retained, Some(canonical.id.clone())))
    }

    pub(crate) fn unoccupied_personal_listing_match<'a>(
        catalog: &'a Catalog,
        connection: &rusqlite::Connection,
        retained: &PortListing,
    ) -> Result<Option<&'a PortListing>> {
        let Some(canonical) = catalog.canonical_for_private_github_listing(retained) else {
            return Ok(None);
        };
        let deferred = Self::has_deferred_personal_aliases(connection)?
            && connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM deferred_personal_catalog_aliases
                    WHERE personal_id=?1 AND canonical_id=?2)",
                [&retained.id, &canonical.id],
                |row| row.get::<_, bool>(0),
            )?;
        Ok(
            (!deferred && !Self::canonical_target_occupied(connection, &canonical.id)?)
                .then_some(canonical),
        )
    }

    fn personal_alias_is_busy(
        connection: &rusqlite::Connection,
        personal_id: &str,
        canonical_id: &str,
    ) -> Result<bool> {
        Ok(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM launch_sessions WHERE port_id IN (?1, ?2) AND outcome IS NULL)
                OR EXISTS(SELECT 1 FROM lifecycle_operations WHERE port_id IN (?1, ?2))
                OR EXISTS(SELECT 1 FROM activity_history
                    WHERE target_id IN (?1, ?2) AND target_kind='port' AND status='running'
                        AND cancellation_phase IS NOT NULL
                        AND operation IN ('register_external', 'relink_external', 'remove_external'))",
            [personal_id, canonical_id],
            |row| row.get(0),
        )?)
    }

    fn has_deferred_personal_aliases(connection: &rusqlite::Connection) -> Result<bool> {
        Ok(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table'
                AND name='deferred_personal_catalog_aliases')",
            [],
            |row| row.get(0),
        )?)
    }

    /// The lock on a first association is local, derived progress. Resolution
    /// always rechecks the signed match and canonical occupancy independently.
    pub(crate) fn defer_new_personal_aliases(
        connection: &rusqlite::Connection,
        prior: Option<&Catalog>,
        selected: &Catalog,
    ) -> Result<()> {
        Self::settle_deferred_personal_aliases(connection, None)?;
        if !Library::has_personal_registration_candidates_from(connection)? {
            return Ok(());
        }
        for id in Library::external_runtime_port_ids_from(connection)? {
            let Some(repository_id) = portcove_listing_carrier::admitted_github_repository_id(&id)
            else {
                continue;
            };
            // A potential key can only defer. Resolution validates the private
            // retained registration before demonstrating the actual association.
            let Some(canonical) = selected.canonical_for_personal_github_key(&id, repository_id)
            else {
                continue;
            };
            let already_matched = prior
                .and_then(|catalog| catalog.canonical_for_personal_github_key(&id, repository_id))
                .is_some_and(|entry| entry.id == canonical.id);
            if already_matched
                || (!Self::canonical_target_occupied(connection, &canonical.id)?
                    && !Self::personal_alias_is_busy(connection, &id, &canonical.id)?)
            {
                continue;
            }
            connection.execute_batch(
                "CREATE TABLE IF NOT EXISTS deferred_personal_catalog_aliases (
                    personal_id TEXT NOT NULL PRIMARY KEY REFERENCES external_runtime_registrations(port_id) ON DELETE CASCADE,
                    canonical_id TEXT NOT NULL
                 ) WITHOUT ROWID;",
            )?;
            connection.execute(
                "INSERT INTO deferred_personal_catalog_aliases(personal_id, canonical_id) VALUES(?1, ?2)
                 ON CONFLICT(personal_id) DO UPDATE SET canonical_id=excluded.canonical_id",
                [&id, &canonical.id],
            )?;
        }
        Ok(())
    }

    pub(crate) fn settle_deferred_personal_aliases(
        connection: &rusqlite::Connection,
        port_id: Option<&str>,
    ) -> Result<()> {
        if !Self::has_deferred_personal_aliases(connection)? {
            return Ok(());
        }
        let mut statement = connection.prepare(
            "SELECT personal_id, canonical_id FROM deferred_personal_catalog_aliases
             WHERE ?1 IS NULL OR personal_id=?1 OR canonical_id=?1",
        )?;
        let pairs = statement
            .query_map([port_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (personal_id, canonical_id) in pairs {
            if !Self::canonical_target_occupied(connection, &canonical_id)?
                && !Self::personal_alias_is_busy(connection, &personal_id, &canonical_id)?
            {
                connection.execute(
                    "DELETE FROM deferred_personal_catalog_aliases WHERE personal_id=?1 AND canonical_id=?2",
                    [&personal_id, &canonical_id],
                )?;
            }
        }
        Ok(())
    }

    pub(super) fn retry_personal_aliases(&self, port_id: Option<&str>) -> Result<()> {
        let mut connection = self.library.connection()?;
        if !Self::has_deferred_personal_aliases(&connection)?
            || !connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM deferred_personal_catalog_aliases
                    WHERE ?1 IS NULL OR personal_id=?1 OR canonical_id=?1)",
                [port_id],
                |row| row.get::<_, bool>(0),
            )?
        {
            return Ok(());
        }
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        Self::settle_deferred_personal_aliases(&transaction, port_id)?;
        transaction.commit()?;
        Ok(())
    }

    pub(super) fn retry_personal_aliases_after_operation(&self, port_id: Option<&str>) {
        if let Err(error) = self.retry_personal_aliases(port_id) {
            tracing::warn!(
                component = "catalog",
                error_code = crate::runtime_diagnostics::code_label(error.code),
                "Retry of a deferred personal catalog association failed",
            );
        }
    }

    fn canonical_target_occupied(connection: &rusqlite::Connection, port_id: &str) -> Result<bool> {
        Ok(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM external_runtime_registrations WHERE port_id=?1)
                OR EXISTS(SELECT 1 FROM installs WHERE port_id=?1)
                OR EXISTS(SELECT 1 FROM catalog_downloads WHERE port_id=?1)
                OR EXISTS(SELECT 1 FROM library_memberships WHERE port_id=?1)",
            [port_id],
            |row| row.get(0),
        )?)
    }

    fn has_personal_registration_for_canonical(
        catalog: &Catalog,
        connection: &rusqlite::Connection,
        port_id: &str,
        budget: &mut u64,
    ) -> Result<bool> {
        catalog.listing(port_id)?;
        if Self::canonical_target_occupied(connection, port_id)? {
            return Ok(false);
        }
        Ok(
            Library::personal_runtime_for_canonical_from(connection, catalog, port_id, budget)?
                .is_some(),
        )
    }

    pub(super) fn listing_statuses_from(
        &self,
        catalog: &Catalog,
        strict: &[PortStatus],
        raw: Vec<PortStatus>,
        pending: &[crate::PendingSetupRecord],
    ) -> Result<Vec<crate::PortListingStatus>> {
        let strict = strict
            .iter()
            .map(|status| (status.port_id.as_str(), status))
            .collect::<HashMap<_, _>>();
        let owned = self
            .library
            .all_installs()?
            .into_iter()
            .map(|install| install.port_id)
            .collect::<HashSet<_>>();
        let launching = self
            .library
            .launch_sessions()?
            .into_iter()
            .filter(|session| session.outcome.is_none())
            .map(|session| session.port_id)
            .collect::<HashSet<_>>();
        let members = self
            .library
            .library_memberships()?
            .into_iter()
            .map(|member| (member.port_id.clone(), member))
            .collect::<HashMap<_, _>>();
        raw.into_iter()
            .map(|status| {
                let listing = catalog.listing(&status.port_id)?;
                let status = if let Some(status) = strict.get(status.port_id.as_str()) {
                    (**status).clone()
                } else if status
                    .external_runtime
                    .as_ref()
                    .is_some_and(|record| record.user_selected.is_none())
                {
                    self.status(&status.port_id)?
                } else {
                    self.with_rollback_assessment(self.with_user_selected_readiness(status))
                };
                let has_owner = owned.contains(&status.port_id);
                let launching = launching.contains(&status.port_id);
                let restrictions = EffectiveRestrictions::of(catalog, &status.port_id);
                let mut projected =
                    Self::assess_listing_status(status, has_owner, launching, &restrictions);
                projected.library_membership = members.get(&projected.port_id).cloned();
                projected.canonical_port_id = catalog
                    .personal_canonical_ports
                    .get(&projected.port_id)
                    .cloned();
                if let Some(report) = projected.capabilities.as_mut() {
                    let pending = pending.iter().find(|p| p.port_id == projected.port_id);
                    report.add_setup_context(
                        listing,
                        pending,
                        pending.and_then(|record| self.pending_setup_presentation(record)),
                    );
                    report.add_advisories(listing, &projected.status);
                }
                Ok(projected)
            })
            .collect()
    }

    fn assess_listing_status(
        status: PortStatus,
        has_managed_owner: bool,
        launching: bool,
        restrictions: &EffectiveRestrictions,
    ) -> crate::PortListingStatus {
        use crate::ListingAction;
        let selected = status
            .external_runtime
            .as_ref()
            .is_some_and(|record| record.user_selected.is_some());
        let registered = status.external_runtime.is_some();
        let attach_reason = if has_managed_owner {
            "This port has a Portcove-managed installation. Keep that installation or explicitly remove it before selecting another route."
        } else if registered {
            "This port already has an external registration. Edit its selected executable or remove its registration before choosing another."
        } else {
            "Close the game and resolve its pending launch before selecting an installation."
        };
        let available =
            |action: ListingAction, allowed: bool, reason: &str| crate::ListingActionAssessment {
                action,
                allowed,
                reason: (!allowed).then(|| reason.to_owned()),
            };
        let actions = vec![
            available(
                ListingAction::AttachExisting,
                !has_managed_owner && !registered && !launching,
                attach_reason,
            ),
            available(
                ListingAction::RelinkExisting,
                selected && !has_managed_owner && !launching,
                "Relinking requires a user-selected registration with no active launch.",
            ),
            available(
                ListingAction::Launch,
                status
                    .readiness
                    .as_ref()
                    .is_some_and(|readiness| readiness.launchable)
                    && !launching,
                "The registered installation is not ready to launch, or a launch is already active.",
            ),
            available(
                ListingAction::RemoveRegistration,
                registered && !has_managed_owner && !launching,
                "Registration removal requires an external installation with no active launch.",
            ),
        ];
        crate::PortListingStatus {
            port_id: status.port_id.clone(),
            canonical_port_id: None,
            capabilities: Some(crate::PortCapabilityReport::from_status(
                &status,
                &actions,
                restrictions,
            )),
            download_hold: restrictions.download_hold_on(crate::Platform::current().ok()),
            status,
            actions,
            library_membership: None,
        }
    }

    /// Saves reviewed games to the Library without registering, acquiring,
    /// preparing, installing or launching anything. Games already installed,
    /// externally registered or pending setup are reported, not duplicated.
    pub fn add_games_to_library(
        &self,
        requests: &[crate::LibraryMembershipRequest],
    ) -> Result<Vec<crate::LibraryMembershipOutcome>> {
        self.add_games_to_library_from(requests, |connection| {
            crate::catalog_store::load_catalog_from(connection, Library::now())
                .map(|(catalog, _)| catalog)
        })
    }

    pub(super) fn add_games_to_library_from(
        &self,
        requests: &[crate::LibraryMembershipRequest],
        resolve_catalog: impl FnOnce(&rusqlite::Connection) -> Result<Catalog>,
    ) -> Result<Vec<crate::LibraryMembershipOutcome>> {
        for request in requests {
            request.validate()?;
            self.catalog.listing(&request.port_id)?;
        }
        let connection = self.library.connection()?;
        let mut present = std::collections::HashSet::new();
        for request in requests {
            let (occupied, _) = Library::port_state_footprints(
                &connection,
                std::slice::from_ref(&request.port_id),
            )?;
            let status = self
                .library
                .status(&request.port_id, ReleaseChannel::Stable)?;
            if status.active.is_some()
                || status.external_runtime.is_some()
                || (occupied.contains(&request.port_id)
                    && Self::pending_setups_from(&connection)?
                        .iter()
                        .any(|pending| pending.port_id == request.port_id))
            {
                present.insert(request.port_id.clone());
            }
        }
        drop(connection);
        let mut budget = crate::library::MAX_RETAINED_REGISTRATION_BYTES;
        let mut resolver = Some(resolve_catalog);
        let mut current = None;
        self.library.add_library_memberships_with_check(
            requests,
            &present,
            |connection, port_id| {
                if let Some(resolve) = resolver.take() {
                    // No catalog resolution is needed for a library with no
                    // possible personal GitHub registration.
                    if Library::has_personal_registration_candidates_from(connection)? {
                        current = Some(resolve(connection)?);
                    }
                }
                let Some(catalog) = &current else {
                    return Ok(false);
                };
                Self::has_personal_registration_for_canonical(
                    catalog,
                    connection,
                    port_id,
                    &mut budget,
                )
            },
        )
    }

    pub fn library_memberships(&self) -> Result<Vec<crate::LibraryMembership>> {
        self.library.library_memberships()
    }

    pub fn remove_library_membership(&self, port_id: &str) -> Result<bool> {
        let removed = self.library.remove_library_membership(port_id)?;
        if removed {
            self.retry_personal_aliases_after_operation(Some(port_id));
        }
        Ok(removed)
    }
}

fn listing_resource_url(listing: &crate::PortListing, url: &str) -> bool {
    listing.project_url == url
        || listing
            .funding_urls
            .iter()
            .flatten()
            .any(|reviewed| reviewed == url)
        || [
            Some(listing.project_url.as_str()),
            listing.release_url.as_deref(),
        ]
        .into_iter()
        .flatten()
        .filter_map(repository_updates_url)
        .any(|reviewed| reviewed == url)
        || super::advisories::reviewed_advisory_url(listing, url)
        || [
            listing.release_url.as_deref(),
            listing.setup_url.as_deref(),
            listing
                .manual_setup
                .as_ref()
                .and_then(|guide| guide.help_url.as_deref()),
        ]
        .into_iter()
        .flatten()
        .any(|reviewed| reviewed == url)
        || listing.media.iter().any(|media| {
            [
                media.url.as_str(),
                media.source_url.as_str(),
                media.rights_url.as_str(),
            ]
            .contains(&url)
        })
        || listing.artwork.as_ref().is_some_and(|artwork| {
            url == format!("https://www.igdb.com/games/{}", artwork.game_slug)
        })
}

/// A single release page of the port's own GitHub or GitLab release repository on
/// its public web host, named by a plain tag. Any other path, host, query,
/// fragment or encoded tag is refused.
pub(crate) fn release_page_url(port: &crate::PortDefinition, url: &str) -> bool {
    let Some(segments) = crate::release_notes::repository_segments(&port.release.repository) else {
        return false;
    };
    let prefix = match port.release.provider {
        crate::ReleaseSource::Github => {
            format!("https://github.com/{}/releases/tag/", segments.join("/"))
        }
        crate::ReleaseSource::Gitlab => {
            format!("https://gitlab.com/{}/-/releases/", segments.join("/"))
        }
        _ => return false,
    };
    url.strip_prefix(&prefix)
        .is_some_and(crate::release_notes::linkable_tag)
}

/// A single navigation destination derived from a reviewed repository identity.
/// This does not authorize repository descendants, acquisition or execution.
fn repository_updates_url(value: &str) -> Option<String> {
    if value.len() > 4096 || value.trim() != value || value.chars().any(char::is_control) {
        return None;
    }
    let url = reqwest::Url::parse(value).ok()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let parts = url
        .path()
        .trim_end_matches('/')
        .strip_prefix('/')?
        .split('/')
        .collect::<Vec<_>>();
    let component = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    };
    let (project, suffix) = match url.host_str()? {
        "github.com" if parts.len() >= 2 && (parts.len() == 2 || parts[2] == "releases") => {
            (&parts[..2], "/releases")
        }
        "gitlab.com" => {
            let end = parts
                .iter()
                .position(|part| *part == "-")
                .unwrap_or(parts.len());
            if end < 2 || (end < parts.len() && parts.get(end + 1) != Some(&"releases")) {
                return None;
            }
            (&parts[..end], "/-/releases")
        }
        _ => return None,
    };
    if !project.iter().all(|part| component(part)) {
        return None;
    }
    let repository = project.last()?;
    let repository = repository.strip_suffix(".git").unwrap_or(repository);
    if !component(repository) {
        return None;
    }
    Some(format!(
        "https://{}/{}/{repository}{suffix}",
        url.host_str()?,
        project[..project.len() - 1].join("/")
    ))
}

#[cfg(test)]
mod resource_url_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn release_pages_follow_each_provider_layout_for_the_port_repository() {
        let catalog = Catalog::embedded().unwrap();
        let gitlab = catalog.port("extreme-g-recompiled").unwrap();
        assert!(release_page_url(
            gitlab,
            "https://gitlab.com/sonicdcer/ExtremeGRecomp/-/releases/v1.0.0"
        ));
        for refused in [
            "https://github.com/sonicdcer/ExtremeGRecomp/releases/tag/v1.0.0",
            "https://gitlab.com/sonicdcer/ExtremeGRecomp/-/releases/v1.0.0/",
            "https://gitlab.com/sonicdcer/ExtremeGRecomp/-/releases/v1/../x",
            "https://GITLAB.com/sonicdcer/ExtremeGRecomp/-/releases/v1.0.0",
            "https://gitlab.com/sonicdcer/ExtremeGRecomp/-/releases/v1\\x",
            "https://gitlab.com/other/ExtremeGRecomp/-/releases/v1.0.0",
        ] {
            assert!(!release_page_url(gitlab, refused), "{refused}");
        }
    }

    #[test]
    fn reviewed_funding_links_open_only_exactly() {
        let temporary = tempfile::tempdir().unwrap();
        let mut service =
            PortcoveService::new(Library::open(temporary.path().join("library")).unwrap()).unwrap();
        let listing = serde_json::from_value(json!({
            "id":"funded-project","name":"Funded project","summary":"Navigation fixture.",
            "project_url":"https://example.org/project",
            "funding_urls":["https://github.com/sponsors/owner","https://ko-fi.com/owner"]
        }))
        .unwrap();
        service.catalog = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#)
            .unwrap()
            .with_listing_document(crate::CatalogListingDocument {
                format_version: 10,
                listings: vec![listing],
            })
            .unwrap();
        for url in [
            "https://github.com/sponsors/owner",
            "https://ko-fi.com/owner",
        ] {
            assert!(service.is_reviewed_resource_url(url).unwrap(), "{url}");
        }
        for url in [
            "https://github.com/sponsors/other",
            "https://ko-fi.com/owner/",
            "https://ko-fi.com/owner?from=elsewhere",
            "http://ko-fi.com/owner",
        ] {
            assert!(!service.is_reviewed_resource_url(url).unwrap(), "{url}");
        }
    }

    #[test]
    fn repository_update_handoff_is_one_canonical_reviewed_destination() {
        let temporary = tempfile::tempdir().unwrap();
        let mut service =
            PortcoveService::new(Library::open(temporary.path().join("library")).unwrap()).unwrap();
        let listings = [
            (
                "github-project",
                "https://github.com/owner/game.git",
                Some("https://github.com/owner/game/releases/tag/v1"),
            ),
            (
                "gitlab-project",
                "https://gitlab.com/group/subgroup/game.git",
                Some("https://gitlab.com/group/subgroup/game/-/releases/v2"),
            ),
            (
                "release-only",
                "https://example.org/project",
                Some("https://github.com/owner/packager/releases/tag/v3"),
            ),
        ]
        .into_iter()
        .map(|(id, project, release)| {
            serde_json::from_value(json!({
                "id":id,"name":"Reviewed repository", "summary":"Navigation fixture.",
                "project_url":project,"release_url":release,"platforms":[],"availability":"unknown"
            }))
            .unwrap()
        })
        .collect();
        service.catalog = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#)
            .unwrap()
            .with_listing_document(crate::CatalogListingDocument {
                format_version: 1,
                listings,
            })
            .unwrap();
        for url in [
            "https://github.com/owner/game/releases",
            "https://gitlab.com/group/subgroup/game/-/releases",
            "https://github.com/owner/packager/releases",
        ] {
            assert!(service.is_reviewed_resource_url(url).unwrap(), "{url}");
        }
        for url in [
            "https://github.com/foreign/game/releases",
            "https://github.com/owner/another-game/releases",
            "https://github.com/owner/game/releases?redirect=elsewhere",
            "https://github.com/owner/game/releases#changed",
            "https://github.com/owner/game/releases/latest",
            "https://github.com/owner/game/releases/download/v2/game.exe",
            "https://github.com/owner/game/issues",
            "https://gitlab.com/group/foreign/game/-/releases",
            "https://gitlab.com/group/subgroup/game/-/releases/v3",
            "https://github.com.evil.example/owner/game/releases",
            "https://player:secret@github.com/owner/game/releases",
            "https://github.com:8443/owner/game/releases",
        ] {
            assert!(!service.is_reviewed_resource_url(url).unwrap(), "{url}");
        }
        for source in [
            "http://github.com/owner/game",
            "https://player:secret@github.com/owner/game",
            "https://github.com:8443/owner/game",
            "https://github.com.evil.example/owner/game",
            "https://github.com/owner/game/blob/main/README.md",
            "https://gitlab.com/group/game/-/blob/main/README.md",
            " https://github.com/owner/game",
            "https://github.com/owner/game\n",
            "https://github.com/owner/game/releases/\u{85}",
        ] {
            assert!(repository_updates_url(source).is_none(), "{source}");
        }
        assert!(
            repository_updates_url(&format!(
                "https://github.com/owner/game/releases?note={}",
                "🎮".repeat(2000)
            ))
            .is_none()
        );
    }

    #[test]
    fn handoff_accepts_only_exact_reviewed_current_listing_and_media_resources() {
        let temporary = tempfile::tempdir().unwrap();
        let mut service =
            PortcoveService::new(Library::open(temporary.path().join("library")).unwrap()).unwrap();
        let image_url = format!(
            "https://raw.githubusercontent.com/owner/media/{}/image.png",
            "a".repeat(40)
        );
        let listing: crate::PortListing = serde_json::from_value(json!({
            "id":"resource-fixture", "name":"Resource fixture", "summary":"Reviewed descriptive links only.",
            "project_url":"https://example.com/project", "release_url":"https://example.com/releases/v1",
            "setup_url":"https://example.com/setup",
            "manual_setup":{"steps":[{"title":"Read setup", "instruction":"Use upstream instructions."}],"warnings":[],"help_url":"https://example.com/manual"},
            "media":[{"id":"image", "role":"screenshot", "subject":{"kind":"port","port_id":"resource-fixture"},
                "caption":"A synthetic image fixture.", "url":image_url, "sha256":"b".repeat(64), "width":640, "height":360,
                "attribution":"Fixture author", "source_url":"https://example.com/image/source", "license":"CC0-1.0", "rights_url":"https://example.com/image/rights"}]
        })).unwrap();
        service.catalog = Catalog::from_json(r#"{"schema_version":1,"ports":[]}"#)
            .unwrap()
            .with_listing_document(crate::CatalogListingDocument {
                format_version: 3,
                listings: vec![listing],
            })
            .unwrap();
        for url in [
            "https://example.com/project",
            "https://example.com/releases/v1",
            "https://example.com/setup",
            "https://example.com/manual",
            image_url.as_str(),
            "https://example.com/image/source",
            "https://example.com/image/rights",
        ] {
            assert!(service.is_reviewed_resource_url(url).unwrap(), "{url}");
        }
        for url in [
            "http://example.com/project",
            "file:///tmp/image.png",
            "javascript:alert(1)",
            "https://user:password@example.com/project",
            "https://example.com.evil/project",
            "https://example.com/project?redirect=elsewhere",
            "https://example.com/other",
            "https://example.com/image/rights#changed",
            " https://example.com/project",
        ] {
            assert!(!service.is_reviewed_resource_url(url).unwrap(), "{url}");
        }
    }
}
