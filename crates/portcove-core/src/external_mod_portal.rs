//! Upstream-owned mod websites and read-only catalogs. These grant no download,
//! import or install capability.
use crate::{
    Catalog, ModPortalSite, ModProviderBinding, ModSourceAuthority, ModSourceKind, Platform,
    PortDefinition,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The site family a portal belongs to, for its link label.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExternalModSite {
    NexusMods,
    ModIo,
    ModDb,
    Quaddicted,
    CommunitySite,
}

/// A read-only provider browser Core can run for a portal.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExternalModBrowser {
    Quaddicted,
    ModDbFeed,
    ProviderCatalog,
}

/// Exact provider coordinates from an accepted or explicitly selected game page.
/// Use the original path spelling so normalization cannot erase unrelated segments.
fn catalog_scope(link: &str) -> Option<ModProviderBinding> {
    let binding = if let Some(game) = link.strip_prefix("https://gamebanana.com/games/") {
        let game = game.strip_suffix('/').unwrap_or(game);
        let game_id: u64 = game.parse().ok()?;
        if game_id.to_string() != game {
            return None;
        }
        ModProviderBinding::Gamebanana { game_id }
    } else {
        let community = link.strip_prefix("https://thunderstore.io/c/")?;
        ModProviderBinding::Thunderstore {
            community: community.strip_suffix('/').unwrap_or(community).into(),
        }
    };
    binding.valid_coordinates().then_some(binding)
}

/// The two authenticated discovery paths use different provenance IDs.
/// Keep the local browser choice tied to their exact common coordinate.
pub(crate) fn is_generated_thunderstore_source(source: &str) -> bool {
    let numeric_id = |raw: &str| {
        raw.parse::<u64>()
            .is_ok_and(|id| id != 0 && id.to_string() == raw)
    };
    source
        .strip_prefix("obs-gh-thunderstore-")
        .is_some_and(numeric_id)
        || source
            .strip_prefix("obs-ts-")
            .and_then(|tail| tail.split_once('-'))
            .is_some_and(|(id, uuid)| numeric_id(id) && uuid::Uuid::parse_str(uuid).is_ok())
}

pub(crate) fn generated_thunderstore_community(portal: &ExternalModPortal) -> Option<String> {
    if portal.site != ExternalModSite::CommunitySite
        || !is_generated_thunderstore_source(&portal.source)
    {
        return None;
    }
    let ModProviderBinding::Thunderstore { community } = catalog_scope(&portal.url)? else {
        return None;
    };
    Some(community)
}

fn descriptive_portal(
    source: String,
    site: ExternalModSite,
    name: String,
    url: String,
    instructions: String,
) -> ExternalModPortal {
    let browse_available = catalog_scope(&url).is_some();
    ExternalModPortal {
        source,
        site,
        name,
        url,
        instructions,
        browser: browse_available.then_some(ExternalModBrowser::ProviderCatalog),
        browse_available,
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ExternalModPortal {
    /// The declared source ID. Clients pass it back to open a page.
    pub source: String,
    pub site: ExternalModSite,
    /// Player-facing site or collection name from the catalog.
    pub name: String,
    pub url: String,
    /// Catalog-authored setup guide for files from this source.
    pub instructions: String,
    /// The read-only browser this source can use, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser: Option<ExternalModBrowser>,
    /// The current port and platform qualify for the optional read-only provider browser.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub browse_available: bool,
}

fn site_label(site: ModPortalSite) -> ExternalModSite {
    match site {
        ModPortalSite::NexusMods => ExternalModSite::NexusMods,
        ModPortalSite::ModIo => ExternalModSite::ModIo,
        ModPortalSite::ModDb => ExternalModSite::ModDb,
        ModPortalSite::CommunitySite => ExternalModSite::CommunitySite,
    }
}

fn listing_portal(link: &crate::ListingModPortal) -> ExternalModPortal {
    descriptive_portal(
        link.id.clone(),
        site_label(link.site),
        link.name.clone(),
        link.url.clone(),
        link.instructions.clone(),
    )
}

fn portal(
    port: &PortDefinition,
    platform: Option<Platform>,
    source: &crate::ModSource,
) -> Option<ExternalModPortal> {
    let (site, browser, browse_available) = match &source.source {
        ModSourceKind::ExternalPortal { site, .. } => (site_label(*site), None, false),
        ModSourceKind::Quaddicted { .. } => (
            ExternalModSite::Quaddicted,
            Some(ExternalModBrowser::Quaddicted),
            platform
                .is_some_and(|platform| crate::mod_source::quaddicted(port, platform).is_some()),
        ),
        ModSourceKind::ModDbFeed { .. } => (
            ExternalModSite::ModDb,
            Some(ExternalModBrowser::ModDbFeed),
            platform.is_some_and(|platform| {
                crate::quake_mod_browser::moddb_scope(port, platform).is_some()
            }),
        ),
        // GitHub release sources have their own view and inspection route.
        ModSourceKind::GithubRelease { .. } => return None,
    };
    Some(ExternalModPortal {
        source: source.id.clone(),
        site,
        name: source.name.clone()?,
        url: source.link(),
        instructions: source.instructions.clone()?,
        browser,
        browse_available: browse_available && source.allows(ModSourceAuthority::Browse),
    })
}

pub(crate) fn portals(
    catalog: &Catalog,
    id: &str,
    platform: Option<Platform>,
) -> Vec<ExternalModPortal> {
    let port = catalog.port(id).ok();
    let mut sources = Vec::new();
    if let Some(port) = port {
        let presented_platform =
            platform.filter(|platform| crate::mod_source::presented_on(catalog, port, *platform));
        sources.extend(
            port.mod_sources
                .iter()
                .filter(|source| {
                    source.is_platform_independent_portal()
                        || presented_platform.is_some_and(|platform| source.offered_on(platform))
                })
                .filter_map(|source| portal(port, platform, source)),
        );
    }
    // The signed listing can update edition and evidence details independently
    // of the installed definition. Match the project and original game subject.
    if let Ok(listing) = catalog.listing(id)
        && port.is_none_or(|port| {
            port.project_url == listing.project_url
                && port
                    .presentation
                    .as_ref()
                    .and_then(|presentation| presentation.original_game.as_ref())
                    .map(|game| game.id.as_str())
                    == listing.original_game.as_ref().map(|game| game.id.as_str())
        })
    {
        sources.extend(
            listing
                .mod_portals
                .iter()
                .filter(|link| {
                    port.is_none_or(|port| {
                        port.mod_sources.iter().all(|source| source.id != link.id)
                    })
                })
                .map(listing_portal),
        );
    }
    let mut communities = std::collections::HashSet::new();
    sources.retain(|portal| {
        generated_thunderstore_community(portal)
            .is_none_or(|community| communities.insert(community))
    });
    sources
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AutomaticModPortal {
    pub source: String,
    pub name: String,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ModPortalPreferenceView {
    pub preferences: crate::ModPortalPreferences,
    pub automatic_sources: Vec<AutomaticModPortal>,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ModPortalsView {
    pub external_mod_portals: Vec<ExternalModPortal>,
    pub mod_portal_preferences: ModPortalPreferenceView,
}

pub(crate) fn project_mod_portals(
    mut offered: Vec<ExternalModPortal>,
    preferences: crate::ModPortalPreferences,
) -> ModPortalsView {
    let automatic_sources = offered
        .iter()
        .map(|portal| AutomaticModPortal {
            source: portal.source.clone(),
            name: portal.name.clone(),
        })
        .collect();
    offered.retain(|portal| {
        preferences
            .choices
            .hidden_sources
            .binary_search(&portal.source)
            .is_err()
    });
    if let Some(page) = &preferences.choices.local_page {
        offered.push(descriptive_portal(
            crate::mod_portal_preferences::LOCAL_PAGE_SOURCE.into(),
            ExternalModSite::CommunitySite,
            page.name.clone(),
            page.url.clone(),
            "Your mod website".into(),
        ));
    }
    ModPortalsView {
        external_mod_portals: offered,
        mod_portal_preferences: ModPortalPreferenceView {
            preferences,
            automatic_sources,
        },
    }
}

impl crate::PortcoveService {
    pub(crate) fn external_provider_scope(
        &self,
        port_id: &str,
        source: &str,
        expected_url: Option<&str>,
    ) -> crate::Result<ModProviderBinding> {
        self.effective_external_mod_portals(port_id, Platform::current().ok())?
            .external_mod_portals
            .iter()
            .find(|portal| {
                portal.source == source
                    && expected_url.is_none_or(|url| portal.url == url)
                    && portal.browse_available
                    && portal.browser == Some(ExternalModBrowser::ProviderCatalog)
            })
            .and_then(|portal| catalog_scope(&portal.url))
            .ok_or_else(|| {
                crate::PortcoveError::unsupported("This source has no supported provider catalog")
            })
    }

    pub(crate) fn mod_portal_offers(
        &self,
        connection: &rusqlite::Connection,
        port_id: &str,
        platform: Option<Platform>,
    ) -> crate::Result<Vec<ExternalModPortal>> {
        let catalog = self.catalog();
        if catalog.listing(port_id).is_ok()
            || catalog.port(port_id).is_ok()
            || portcove_listing_carrier::admitted_github_repository_id(port_id).is_none()
        {
            return Ok(portals(catalog, port_id, platform));
        }
        let mut budget = crate::library::MAX_RETAINED_REGISTRATION_BYTES;
        let Some((record, retained)) = crate::Library::external_runtime_with_port_bounded_from(
            connection,
            port_id,
            &mut budget,
        )?
        else {
            return Ok(Vec::new());
        };
        let Some(canonical) = Self::unoccupied_personal_listing_match(
            catalog,
            connection,
            retained.listing(port_id)?,
        )?
        else {
            return Ok(Vec::new());
        };
        if record.user_selected.is_none() {
            return Ok(Vec::new());
        }
        // Reuse every applicable signed source, including websites declared in
        // a full definition. Only a descriptive provider catalog can browse
        // under the retained registration, without that definition's adapter.
        let mut offered = portals(catalog, &canonical.id, platform);
        for portal in &mut offered {
            if portal.browser != Some(ExternalModBrowser::ProviderCatalog) {
                portal.browser = None;
                portal.browse_available = false;
            }
        }
        Ok(offered)
    }

    /// Recheck that a clicked destination belongs to the selected port and source.
    pub async fn review_external_mod_source_page(
        &self,
        port_id: &str,
        source: &str,
        url: &str,
    ) -> crate::Result<String> {
        let platform = Platform::current().ok();
        let capability = self
            .effective_external_mod_portals(port_id, platform)?
            .external_mod_portals
            .into_iter()
            .find(|portal| portal.source == source)
            .ok_or_else(|| {
                crate::PortcoveError::unsupported("This port has no reviewed route for this source")
            })?;
        if capability.url == url {
            return Ok(capability.url);
        }
        if capability.browse_available
            && let Some(platform) = platform
        {
            match capability.browser {
                Some(ExternalModBrowser::Quaddicted) => {
                    return self.review_quaddicted_page(port_id, platform, url).await;
                }
                Some(ExternalModBrowser::ModDbFeed) => {
                    return self.review_moddb_notice(port_id, platform, url).await;
                }
                Some(ExternalModBrowser::ProviderCatalog) | None => {}
            }
        }
        Err(crate::PortcoveError::verification(
            "This page is outside the reviewed portal",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exact_provider_game_pages_supply_descriptive_coordinates() {
        assert_eq!(
            catalog_scope("https://gamebanana.com/games/16121"),
            Some(ModProviderBinding::Gamebanana { game_id: 16121 })
        );
        assert_eq!(
            catalog_scope("https://thunderstore.io/c/exact-game/"),
            Some(ModProviderBinding::Thunderstore {
                community: "exact-game".into()
            })
        );
        for address in [
            "https://gamebanana.com.evil.example/games/16121",
            "https://gamebanana.com:443/games/16121",
            "https://gamebanana.com/games/+16121",
            "https://gamebanana.com/games/016121",
            "https://gamebanana.com/games/9007199254740992",
            "https://gamebanana.com/games/16121?name=some-game",
            "https://thunderstore.io/c/another/../exact-game",
            "https://thunderstore.io/c/exact-game/p/mod",
            "https://thunderstore.io/c/exact-game#mods",
            "https://thunderstore.io/c/exact%2dgame/",
            "https://thunderstore.io/c/-exact-game/",
        ] {
            assert_eq!(catalog_scope(address), None, "{address}");
        }
    }

    #[test]
    fn listing_and_player_selected_provider_pages_never_supply_install_bindings() {
        let (_temporary, mut service, _) = crate::retained_build::tests::fixture();
        let mut document =
            crate::CatalogListingDocument::from_json(include_str!("../catalog/listings.json"))
                .unwrap();
        let listing = document
            .listings
            .iter_mut()
            .find(|listing| {
                service.catalog().port(&listing.id).is_err()
                    && service.catalog().listing(&listing.id).is_ok()
            })
            .unwrap();
        let id = listing.id.clone();
        listing.mod_portals = vec![crate::ListingModPortal {
            id: "catalog-mods".into(),
            site: ModPortalSite::CommunitySite,
            name: "GameBanana".into(),
            url: "https://gamebanana.com/games/16121".into(),
            instructions: "Browse this community's mods.".into(),
        }];
        document.format_version = document.format_version.max(16);
        service.replace_catalog_for_test(
            service
                .catalog()
                .clone()
                .with_listing_document(document)
                .unwrap(),
        );
        assert!(service.catalog().port(&id).is_err());
        let offered = portals(service.catalog(), &id, None);
        assert_eq!(
            offered[0].browser,
            Some(ExternalModBrowser::ProviderCatalog)
        );
        assert!(offered[0].browse_available);
        assert_eq!(
            service
                .external_provider_scope(
                    &id,
                    "catalog-mods",
                    Some("https://gamebanana.com/games/16121")
                )
                .unwrap(),
            ModProviderBinding::Gamebanana { game_id: 16121 }
        );
        let choices = crate::ModPortalChoices {
            local_page: Some(crate::LocalModPage {
                name: "Thunderstore".into(),
                url: "https://thunderstore.io/c/exact-game/".into(),
            }),
            hidden_sources: vec!["catalog-mods".into()],
        };
        service.set_mod_portal_preferences(&id, 0, choices).unwrap();
        assert!(
            service
                .external_provider_scope(&id, "catalog-mods", None)
                .is_err()
        );
        assert_eq!(
            service
                .external_provider_scope(
                    &id,
                    crate::mod_portal_preferences::LOCAL_PAGE_SOURCE,
                    None
                )
                .unwrap(),
            ModProviderBinding::Thunderstore {
                community: "exact-game".into()
            }
        );
        assert!(
            service
                .external_provider_scope(
                    &id,
                    crate::mod_portal_preferences::LOCAL_PAGE_SOURCE,
                    Some("https://thunderstore.io/c/previous-community/")
                )
                .is_err()
        );
        assert!(service.catalog().port(&id).is_err());
    }

    #[tokio::test]
    async fn a_browser_only_link_checks_port_source_and_exact_page_before_opening() {
        let root = tempfile::tempdir().unwrap();
        let library = crate::Library::open(root.path().join("library")).unwrap();
        let service = crate::PortcoveService::new_read_only(library).unwrap();
        let platform = Platform::current().unwrap();
        let (port, portal) = service
            .catalog()
            .ports()
            .iter()
            .find_map(|port| {
                portals(service.catalog(), &port.id, Some(platform))
                    .into_iter()
                    .find(|portal| portal.browser.is_none())
                    .map(|portal| (port.id.clone(), portal))
            })
            .expect("the catalog declares a link-out portal on this host");
        assert_eq!(
            service
                .review_external_mod_source_page(&port, &portal.source, &portal.url)
                .await
                .unwrap(),
            portal.url
        );
        assert!(
            service
                .review_external_mod_source_page(
                    &port,
                    &portal.source,
                    &format!("{}?download=true", portal.url)
                )
                .await
                .is_err()
        );
        assert!(
            service
                .review_external_mod_source_page("starship", &portal.source, &portal.url)
                .await
                .is_err()
        );
        assert!(
            service
                .review_external_mod_source_page(&port, "undeclared-source", &portal.url)
                .await
                .is_err()
        );
    }

    #[test]
    fn public_profile_reads_surface_portals_before_installation() {
        let root = tempfile::tempdir().unwrap();
        let library = crate::Library::open(root.path().join("library")).unwrap();
        let service = crate::PortcoveService::new_read_only(library).unwrap();
        let platform = Platform::current().unwrap();
        let mut seen = 0;
        for port in service.catalog().ports() {
            if portals(service.catalog(), &port.id, Some(platform)).is_empty() {
                continue;
            }
            seen += 1;
            let desktop = service.preview_mod_handoff(&port.id).unwrap();
            let cli = service.mod_setups(&port.id).unwrap();
            assert!(!desktop.external_mod_portals.is_empty());
            assert_eq!(desktop.external_mod_portals, cli.external_mod_portals);
        }
        assert!(seen > 0);
    }

    #[test]
    fn public_profile_reads_keep_listing_portals_across_edition_updates() {
        const PORT_ID: &str = "openrct2-openrct2";
        const PORTAL_ID: &str = "fixture-edition-update";
        let root = tempfile::tempdir().unwrap();
        let library = crate::Library::open(root.path().join("library")).unwrap();
        let mut service = crate::PortcoveService::new_read_only(library).unwrap();
        let catalog = service.catalog().clone();
        let mut listing = catalog.listing(PORT_ID).unwrap().clone();
        listing.mod_portals = vec![crate::ListingModPortal {
            id: PORTAL_ID.into(),
            site: ModPortalSite::CommunitySite,
            name: "Fixture plug-ins".into(),
            url: "https://example.com/plugins".into(),
            instructions: "Browse this community's plug-ins.".into(),
        }];
        let game = listing.original_game.as_mut().unwrap();
        game.evidence_urls
            .push("https://example.com/editions".into());
        game.source_editions.push(crate::SourceEdition {
            id: "fixture-new-edition".into(),
            title: "Fixture New Edition".into(),
            system: Some("pc".into()),
            evidence_urls: vec!["https://example.com/editions".into()],
            verified_sources: Vec::new(),
        });

        let document = |listing| {
            let mut document = catalog.listing_document().clone();
            document.format_version = document.format_version.max(16);
            *document
                .listings
                .iter_mut()
                .find(|row| row.id == PORT_ID)
                .unwrap() = listing;
            document
        };
        service.replace_catalog_for_test(
            catalog
                .clone()
                .with_listing_document(document(listing.clone()))
                .unwrap(),
        );
        let desktop = service.preview_mod_handoff(PORT_ID).unwrap();
        let cli = service.mod_setups(PORT_ID).unwrap();
        assert_eq!(desktop.external_mod_portals, cli.external_mod_portals);
        assert_eq!(
            service
                .preview_mod_setups(PORT_ID)
                .unwrap()
                .external_mod_portals,
            cli.external_mod_portals
        );
        let portal = cli
            .external_mod_portals
            .iter()
            .find(|portal| portal.source == PORTAL_ID)
            .unwrap();
        assert_eq!(portal.url, "https://example.com/plugins");
        assert!(!portal.browse_available);

        let mut different_game = listing.clone();
        different_game.original_game.as_mut().unwrap().id = "fixture-other-game".into();
        let mut missing_game = listing.clone();
        missing_game.original_game = None;
        let mut different_project = listing;
        different_project.project_url = "https://github.com/example/other-project".into();
        different_project.upstream_observation = None;
        for unrelated in [different_game, missing_game, different_project] {
            let catalog = catalog
                .clone()
                .with_listing_document(document(unrelated))
                .unwrap();
            assert!(
                portals(&catalog, PORT_ID, None)
                    .iter()
                    .all(|portal| portal.source != PORTAL_ID)
            );
        }
    }

    #[test]
    fn unrelated_ports_and_unlisted_platforms_do_not_inherit_portals() {
        let catalog = Catalog::embedded().unwrap();
        assert!(portals(&catalog, "starship", Some(Platform::WindowsX86_64)).is_empty());
        assert!(portals(&catalog, "interkarma-daggerfall-unity", None).is_empty());
        assert!(
            portals(
                &catalog,
                "interkarma-daggerfall-unity",
                Some(Platform::MacosAarch64)
            )
            .is_empty()
        );
    }
}
