//! Explicit selection from bounded GitHub release metadata. This does not resolve
//! managed runtime definitions or turn descriptive platform labels into grants.
use super::*;
use crate::acquisition_restriction::{
    DownloadHoldSummary, EffectiveRestrictions, Knowledge, RestrictedOperation, RestrictionState,
    RestrictionSubject, SubjectArtifact,
};
use crate::service::package_selection::{PackageSuitability, assess_package_name};
use crate::{CatalogDownloadCandidate, CatalogDownloadCoverage};
use std::borrow::Cow;

/// Releases the chooser lists by default; a caller can ask for a larger
/// window, in steps, up to `MAX_RELEASE_WINDOW`.
const RELEASE_LIMIT: usize = 10;

/// Releases with an omitted inline asset list that selection may set aside
/// after their own asset read shows nothing offerable. Each costs one
/// request; past this, selection falls back as when nothing is offerable.
const MAX_UNKNOWN_INVENTORY_EXCLUSIONS: usize = 3;

/// Restriction evidence can improve the suggested release. This selection still
/// goes through the normal per-file offer and byte checks.
#[derive(Clone, Copy, Default)]
pub(crate) struct GithubCatalogDownloadScope<'a> {
    pub(crate) other_stream_prefixes: &'a [String],
    pub(crate) listing_namespace: Option<&'a str>,
    pub(crate) listing_rules: Option<(&'a EffectiveRestrictions, Platform)>,
    pub(crate) package_hints: &'a [String],
}

impl GithubCatalogDownloadScope<'_> {
    pub(crate) fn matches_listing_namespace(&self, tag: &str) -> bool {
        self.listing_namespace
            .is_none_or(|namespace| tag_namespace(tag) == Some(namespace))
    }

    /// The listing hold that keeps this known release from being chosen, when
    /// listing rules reach selection. Unrestricted listings hold nothing.
    pub(super) fn release_hold(&self, release: &GithubRelease) -> Option<DownloadHoldSummary> {
        let (rules, platform) = self.listing_rules?;
        rules.release_download_hold(platform, &release.tag_name)
    }

    /// Published, inside this listing's namespace and stream, and not held
    /// with its tag known.
    fn choosable(&self, release: &GithubRelease) -> bool {
        !release.draft
            && self.matches_listing_namespace(&release.tag_name)
            && tag_in_stream(&release.tag_name, self.other_stream_prefixes)
            && self.release_hold(release).is_none()
    }

    /// Where listing rules exist, a release is offerable only when one of its
    /// packages suits this platform and would not be withheld. A provider
    /// digest decides that package exactly. Without one, an artifact-scoped
    /// hold leaves it offerable (the final check on its bytes still refuses a
    /// held artifact), and a whole hold keeps it unless a permit names its
    /// release. An inventory that is not `complete` (GitHub can omit inline
    /// assets; an observation can be cut short) is unknown, not unofferable:
    /// the selected release's own asset read decides it.
    fn offerable(&self, release: &GithubRelease, complete: bool) -> bool {
        !complete || self.offerable_inventory(&release.tag_name, &release.assets)
    }

    /// Whether this inventory of one release holds an offerable package.
    fn offerable_inventory(&self, tag: &str, assets: &[GithubAsset]) -> bool {
        let Some((rules, platform)) = self.listing_rules else {
            return true;
        };
        assets.iter().any(|asset| {
            if assess_package_name(
                &asset.name,
                crate::archive::can_extract_download_archive(&asset.name),
                platform,
                self.package_hints,
            )
            .0 != PackageSuitability::Suitable
            {
                return false;
            }
            let sha256 = asset.digest.as_deref().and_then(parse_digest);
            let mut subject = RestrictionSubject::deferred(RestrictedOperation::Download)
                .on(platform)
                .at_selection();
            subject.release = Knowledge::Known(tag);
            if let Some(sha256) = sha256.as_deref() {
                subject = subject.artifact(SubjectArtifact {
                    version: tag,
                    sha256,
                    asset_name: Some(&asset.name),
                });
            }
            !rules.evaluate(&subject).is_held()
        })
    }

    /// Counts toward the live browse window: a published release in this
    /// namespace that no listing hold keeps from being chosen.
    fn listed_choice(&self, release: &GithubRelease) -> bool {
        !release.draft
            && self.matches_listing_namespace(&release.tag_name)
            && self.release_hold(release).is_none()
    }

    /// The newest channel release a player can download. Where listing rules
    /// exist it must also have an offerable package, so selection steps over a
    /// held release to the newest offerable one. Preview takes the newer of
    /// the newest offerable prerelease and stable release (#9702).
    pub(super) fn select<'a>(
        &self,
        releases: &'a [GithubRelease],
        channel: ReleaseChannel,
        rolling_tag: Option<&str>,
        complete_assets: impl Fn(&GithubRelease) -> bool,
    ) -> Option<&'a GithubRelease> {
        self.select_excluding(
            releases,
            channel,
            rolling_tag,
            complete_assets,
            &std::collections::BTreeSet::new(),
        )
    }

    /// As `select`, skipping releases whose own asset read already showed no
    /// offerable package.
    fn select_excluding<'a>(
        &self,
        releases: &'a [GithubRelease],
        channel: ReleaseChannel,
        rolling_tag: Option<&str>,
        complete_assets: impl Fn(&GithubRelease) -> bool,
        excluded: &std::collections::BTreeSet<u64>,
    ) -> Option<&'a GithubRelease> {
        self.select_in_prefix(
            releases,
            true,
            channel,
            rolling_tag,
            complete_assets,
            excluded,
        )
        .0
    }

    /// Whether this newest-first window already settles `select` for the
    /// channel, so no older release can change the choice (on Preview it must
    /// hold both kinds, or one kind without a comparable version: #9702).
    /// `complete` when the window is the whole history.
    pub(super) fn window_decides(
        &self,
        releases: &[GithubRelease],
        complete: bool,
        channel: ReleaseChannel,
        rolling_tag: Option<&str>,
        complete_assets: impl Fn(&GithubRelease) -> bool,
    ) -> bool {
        matches!(
            self.select_in_prefix(
                releases,
                complete,
                channel,
                rolling_tag,
                complete_assets,
                &std::collections::BTreeSet::new(),
            ),
            (Some(_), true)
        )
    }

    /// The selection over a newest-first prefix (`complete` when it is the
    /// whole history) and whether older releases can still change it.
    fn select_in_prefix<'a>(
        &self,
        releases: &'a [GithubRelease],
        complete: bool,
        channel: ReleaseChannel,
        rolling_tag: Option<&str>,
        complete_assets: impl Fn(&GithubRelease) -> bool,
        excluded: &std::collections::BTreeSet<u64>,
    ) -> (Option<&'a GithubRelease>, bool) {
        let selectable = |release: &GithubRelease| {
            release.id.is_none_or(|id| !excluded.contains(&id))
                && self.choosable(release)
                && self.offerable(release, complete_assets(release))
        };
        let (ordinary, ordinary_decided) = channel_candidate_in_prefix(
            releases,
            complete,
            channel,
            rolling_tag,
            selectable,
            is_beta_release,
            |release| &release.tag_name,
        );
        if let Some((restrictions, platform)) = self
            .listing_rules
            .filter(|(rules, _)| rules.prefers_reviewed_listing_downloads())
        {
            let explicitly_permitted = |release: &GithubRelease| {
                selectable(release)
                    && complete_assets(release)
                    && release.assets.iter().any(|asset| {
                        let Some(sha256) = asset.digest.as_deref().and_then(parse_digest) else {
                            return false;
                        };
                        let subject = RestrictionSubject::deferred(RestrictedOperation::Download)
                            .on(platform)
                            .artifact(SubjectArtifact {
                                version: &release.tag_name,
                                sha256: &sha256,
                                asset_name: Some(&asset.name),
                            })
                            .final_check();
                        restrictions.evaluate(&subject).state == RestrictionState::Permitted
                            && assess_package_name(
                                &asset.name,
                                crate::archive::can_extract_download_archive(&asset.name),
                                platform,
                                self.package_hints,
                            )
                            .0 == PackageSuitability::Suitable
                    })
            };
            let (preferred, preferred_decided) = channel_candidate_in_prefix(
                releases,
                complete,
                channel,
                rolling_tag,
                explicitly_permitted,
                is_beta_release,
                |release| &release.tag_name,
            );
            if preferred.is_some() {
                return (preferred, preferred_decided);
            }
        }
        (ordinary, ordinary_decided)
    }

    /// When the read history has no offerable release, the newest channel
    /// release that is still not held by its tag, so the offer explains its
    /// packages instead of finding no release. A held release is never chosen.
    fn select_unoffered<'a>(
        &self,
        releases: &'a [GithubRelease],
        channel: ReleaseChannel,
        rolling_tag: Option<&str>,
    ) -> Option<&'a GithubRelease> {
        self.listing_rules?;
        select_channel_candidate(
            releases,
            channel,
            rolling_tag,
            |release| self.choosable(release),
            is_beta_release,
            |release| &release.tag_name,
        )
    }
}

fn catalog_download_release(
    release: &GithubRelease,
    selected_id: Option<u64>,
    hold: Option<DownloadHoldSummary>,
) -> crate::CatalogDownloadRelease {
    crate::CatalogDownloadRelease {
        id: release.id.unwrap().into(),
        tag: release.tag_name.clone(),
        preview: is_beta_release(release),
        assets_complete: release.id == selected_id,
        hold,
    }
}

fn tag_namespace(tag: &str) -> Option<&str> {
    let (namespace, version) = tag.rsplit_once('/')?;
    (!namespace.is_empty() && !version.is_empty()).then_some(namespace)
}

/// The exact slash namespace from a listing's authored GitHub tag URL.
pub(crate) fn github_listing_release_namespace(value: &str) -> Result<Option<String>> {
    let Ok(url) = reqwest::Url::parse(value) else {
        return Ok(None);
    };
    if url.query().is_some() || url.fragment().is_some() || repository_from_url(value).is_err() {
        return Ok(None);
    }
    let mut route = url.path().splitn(6, '/').skip(3);
    if route.next() != Some("releases") || route.next() != Some("tag") {
        return Ok(None);
    }
    let Some(encoded) = route.next() else {
        return Ok(None);
    };
    let invalid_tag = || PortcoveError::verification("listing release URL contains an invalid tag");
    let mut bytes = encoded.as_bytes().iter();
    let mut decoded = Vec::with_capacity(encoded.len());
    while let Some(&byte) = bytes.next() {
        if byte == b'%' {
            let hex = [
                *bytes.next().ok_or_else(invalid_tag)?,
                *bytes.next().ok_or_else(invalid_tag)?,
            ];
            let mut value = [0];
            hex::decode_to_slice(hex, &mut value).map_err(|_| invalid_tag())?;
            decoded.push(value[0]);
        } else {
            decoded.push(byte);
        }
    }
    let tag = std::str::from_utf8(&decoded).map_err(|_| invalid_tag())?;
    Ok(tag_namespace(tag).map(str::to_owned))
}
/// The largest release window one request lists (ten pages of 100).
pub(crate) const MAX_RELEASE_WINDOW: usize = 1_000;
/// GitHub allows at most 1,000 assets per release, so this inventory bound is
/// the provider's own completeness limit, not a Portcove cap.
const ASSET_LIMIT: usize = 1_000;

#[derive(Deserialize)]
pub(crate) struct CatalogGithubRepository {
    pub(crate) id: u64,
    pub(crate) full_name: String,
    private: Option<bool>,
}

impl CatalogGithubRepository {
    fn require_valid(&self, expected_id: Option<u64>) -> Result<()> {
        if portcove_listing_carrier::admitted_github_repository_id(&format!("github-{}", self.id))
            != Some(self.id)
            || expected_id.is_some_and(|expected| expected != self.id)
            || repository_from_url(&format!("https://github.com/{}", self.full_name))?
                != self.full_name
        {
            return Err(PortcoveError::verification(
                "GitHub returned a different or invalid repository identity",
            ));
        }
        Ok(())
    }
}

pub(crate) fn repository_from_url(value: &str) -> Result<String> {
    let url = reqwest::Url::parse(value).map_err(|_| {
        PortcoveError::unsupported("upstream releases require a GitHub repository URL")
    })?;
    if url.scheme() != "https"
        || url.host_str() != Some("github.com")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err(PortcoveError::unsupported(
            "self-service downloads currently support GitHub releases",
        ));
    }
    let parts = url
        .path_segments()
        .into_iter()
        .flatten()
        .take(2)
        .collect::<Vec<_>>();
    if parts.len() != 2
        || parts.iter().any(|part| {
            part.is_empty()
                || *part == "."
                || *part == ".."
                || part.len() > 100
                || !part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        })
    {
        return Err(PortcoveError::verification(
            "upstream URL does not identify one GitHub repository",
        ));
    }
    Ok(format!(
        "{}/{}",
        parts[0],
        parts[1].strip_suffix(".git").unwrap_or(parts[1])
    ))
}

fn valid_download_origin(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            )
        )
}

impl GithubReleaseProvider {
    pub(crate) fn for_personal_project_lookup() -> Result<Self> {
        // The fixed anonymous client has no library cache or credentials.
        // Share its request budget across previews and saves in this process.
        static PROVIDER: std::sync::Mutex<Option<GithubReleaseProvider>> =
            std::sync::Mutex::new(None);
        let mut provider = PROVIDER
            .lock()
            .map_err(|_| PortcoveError::state("public GitHub lookup is unavailable"))?;
        if let Some(client) = provider.as_ref() {
            return Ok(client.clone());
        }
        let client = Self::build_with_credential(
            None,
            "https://api.github.com",
            "https://github.com",
            PROVIDER_NETWORK_BOUNDS,
            Some(GithubCredential {
                token: None,
                source: GithubAuthSource::Anonymous,
                environment_variable: None,
                intent: 0,
            }),
            false,
        )?;
        *provider = Some(client.clone());
        Ok(client)
    }

    /// Verify an explicitly supplied public project. Only the repository
    /// address is sent to GitHub; runtime coordinates stay in the caller.
    pub(crate) async fn public_catalog_repository(
        &self,
        project_url: &str,
    ) -> Result<CatalogGithubRepository> {
        let repository = repository_from_url(project_url)?;
        if !project_url
            .strip_suffix('/')
            .unwrap_or(project_url)
            .eq_ignore_ascii_case(&format!("https://github.com/{repository}"))
        {
            return Err(PortcoveError::usage(
                "enter the public GitHub project's main address",
            ));
        }
        let api_url = self.catalog_download_api_repository(&repository, None);
        let current: CatalogGithubRepository = self
            .anonymous_metadata(&api_url, 64 * 1024, "GitHub public project")
            .await?;
        current.require_valid(None)?;
        if current.private != Some(false) {
            return Err(PortcoveError::unsupported("choose a public GitHub project"));
        }
        if !current.full_name.eq_ignore_ascii_case(&repository) {
            return Err(PortcoveError::conflict(
                "this GitHub project has moved; enter its current project address",
            ));
        }
        Ok(current)
    }

    async fn catalog_repository_identity(
        &self,
        repository: &str,
        id: Option<u64>,
    ) -> Result<CatalogGithubRepository> {
        let url = self.catalog_download_api_repository(repository, id);
        let current: CatalogGithubRepository = self.get_json(&url).await?;
        current.require_valid(id)?;
        Ok(current)
    }

    /// The default ten-release window, as fixtures read it.
    #[cfg(test)]
    pub(crate) async fn catalog_download_options(
        &self,
        repository: &str,
        selected_id: Option<u64>,
        channel: ReleaseChannel,
        rolling_tag: Option<&str>,
        other_stream_prefixes: &[String],
    ) -> Result<(
        Vec<CatalogDownloadCandidate>,
        CatalogDownloadCoverage,
        Vec<crate::CatalogDownloadRelease>,
        Option<u64>,
    )> {
        self.catalog_download_options_window(
            (repository, None),
            selected_id,
            channel,
            rolling_tag,
            GithubCatalogDownloadScope {
                other_stream_prefixes,
                listing_namespace: None,
                ..Default::default()
            },
            RELEASE_LIMIT,
        )
        .await
    }

    /// Lists the newest `window` releases (clamped to 10..=1,000), so a chooser
    /// can reach older releases by asking for a larger window.
    pub(crate) async fn catalog_download_options_window(
        &self,
        (repository, repository_id): (&str, Option<u64>),
        selected_id: Option<u64>,
        channel: ReleaseChannel,
        rolling_tag: Option<&str>,
        scope: GithubCatalogDownloadScope<'_>,
        window: usize,
    ) -> Result<(
        Vec<CatalogDownloadCandidate>,
        CatalogDownloadCoverage,
        Vec<crate::CatalogDownloadRelease>,
        Option<u64>,
    )> {
        let api_repository = self.catalog_download_api_repository(repository, repository_id);
        let window = window.clamp(RELEASE_LIMIT, MAX_RELEASE_WINDOW);
        // Where listing rules exist, the window counts releases the player can
        // choose, so the same request reads a whole page to fill it.
        let counts_choosable = scope.listing_rules.is_some();
        let per_page = if counts_choosable {
            PROVIDER_PAGE_SIZE
        } else {
            window.min(PROVIDER_PAGE_SIZE)
        };
        let mut releases: Vec<GithubRelease> = Vec::new();
        let mut history_complete = false;
        // Counting choosable releases reads on until the window is met, the
        // history ends or the existing 1,000-release bound is reached.
        let pages = if counts_choosable {
            MAX_RELEASE_WINDOW.div_ceil(per_page)
        } else {
            window.div_ceil(per_page)
        };
        for page in 1..=pages {
            let url = paginated_url(&api_repository, "releases", page, per_page)?;
            let current: Vec<GithubRelease> = self.get_json(&url).await?;
            if current.len() > per_page {
                return Err(PortcoveError::verification(
                    "upstream release listing exceeds its bound",
                ));
            }
            let short = current.len() < per_page;
            releases.extend(current);
            if short {
                // Whole pages can read past a window that is not a multiple of
                // the page size; history is complete only if nothing beyond the
                // window was hidden.
                history_complete = counts_choosable || releases.len() <= window;
                break;
            }
            if counts_choosable
                && releases
                    .iter()
                    .filter(|release| scope.listed_choice(release))
                    .count()
                    >= window
            {
                break;
            }
        }
        // An inline asset list is authoritative when present; an empty one is
        // unknown until the release's own asset read.
        let inline_complete = |release: &GithubRelease| !release.assets.is_empty();
        if selected_id.is_none() && !history_complete {
            // The newest-first window decides a channel when no older release
            // can change its choice (on Preview: #9702). Otherwise reuse
            // managed discovery's finite completeness policy.
            if !scope.window_decides(&releases, false, channel, rolling_tag, inline_complete) {
                releases = self.releases(&api_repository).await?;
            }
        }
        if let Some(id) = selected_id {
            if id == 0 {
                return Err(PortcoveError::usage("release ID must be nonzero"));
            }
            if !releases.iter().any(|release| release.id == Some(id)) {
                let release: GithubRelease = self
                    .get_json(&format!("{api_repository}/releases/{id}"))
                    .await?;
                if release.id != Some(id) || release.draft {
                    return Err(PortcoveError::verification(
                        "selected release is not published",
                    ));
                }
                releases.push(release);
            }
        }
        let mut ids = std::collections::BTreeSet::new();
        for release in &releases {
            if release.id.is_none_or(|id| id == 0 || !ids.insert(id))
                || release.tag_name.len() > 512
                || release.tag_name.chars().any(char::is_control)
            {
                return Err(PortcoveError::verification(
                    "invalid or repeated release identity",
                ));
            }
        }
        // A release chosen for an unknown inventory whose own asset read shows
        // no offerable package gives way to the next eligible release, up to
        // a small bound; then selection falls back as when nothing is
        // offerable, reusing the inventories already read. Never a held tag.
        let mut excluded = std::collections::BTreeMap::new();
        let (selected, assets) = loop {
            let exhausted = excluded.len() >= MAX_UNKNOWN_INVENTORY_EXCLUSIONS;
            let selected = if let Some(id) = selected_id {
                releases
                    .iter()
                    .find(|release| !release.draft && release.id == Some(id))
                    .filter(|release| scope.matches_listing_namespace(&release.tag_name))
            } else if exhausted {
                scope.select_unoffered(&releases, channel, rolling_tag)
            } else {
                let skipped = excluded.keys().copied().collect();
                scope
                    .select_excluding(&releases, channel, rolling_tag, inline_complete, &skipped)
                    .or_else(|| scope.select_unoffered(&releases, channel, rolling_tag))
            };
            let Some(release) = selected else {
                break (None, Vec::new());
            };
            let id = release.id.unwrap();
            if let Some(assets) = excluded.remove(&id) {
                break (Some(release), assets);
            }
            let assets = self.release_assets_at(&api_repository, id, None).await?;
            if selected_id.is_none()
                && !exhausted
                && release.assets.is_empty()
                && !scope.offerable_inventory(&release.tag_name, &assets)
            {
                excluded.insert(id, assets);
                continue;
            }
            break (Some(release), assets);
        };
        let selected_id = selected.and_then(|release| release.id);
        let mut candidates = Vec::new();
        if let Some(release) = selected {
            let repository = self
                .catalog_repository_for_assets(repository, repository_id, &assets)
                .await?;
            let mut ids = std::collections::BTreeSet::new();
            for asset in &assets {
                let candidate = self.catalog_candidate(&repository, release, asset)?;
                if !ids.insert(candidate.asset_id.clone()) {
                    return Err(PortcoveError::verification("release repeats an asset ID"));
                }
                candidates.push(candidate);
            }
        }
        let summaries: Vec<_> = if counts_choosable {
            // Held releases inside the range read are listed as unavailable in
            // addition to the window of choosable ones.
            let mut choosable = 0;
            let mut hidden = false;
            let summaries = releases
                .iter()
                .filter(|release| {
                    !release.draft && scope.matches_listing_namespace(&release.tag_name)
                })
                .filter_map(|release| {
                    let hold = scope.release_hold(release);
                    let within = choosable < window;
                    if within && hold.is_none() {
                        choosable += 1;
                    }
                    hidden |= !within;
                    (within || release.id == selected_id)
                        .then(|| catalog_download_release(release, selected_id, hold))
                })
                .collect();
            history_complete &= !hidden;
            summaries
        } else {
            releases
                .iter()
                .filter(|release| scope.matches_listing_namespace(&release.tag_name))
                .enumerate()
                .filter(|(index, release)| {
                    !release.draft && (*index < window || release.id == selected_id)
                })
                .map(|(_, release)| catalog_download_release(release, selected_id, None))
                .collect()
        };
        Ok((
            candidates,
            CatalogDownloadCoverage {
                release_limit: window,
                candidate_limit: ASSET_LIMIT,
                releases_checked: usize::from(selected_id.is_some()),
                release_history_complete: history_complete,
                candidates_complete: true,
                limitations: Vec::new(),
            },
            summaries,
            selected_id,
        ))
    }

    pub(crate) fn catalog_download_client(&self, numeric_asset: bool) -> Result<reqwest::Client> {
        let mut headers = reqwest::header::HeaderMap::new();
        if numeric_asset {
            headers.insert(
                reqwest::header::ACCEPT,
                reqwest::header::HeaderValue::from_static("application/octet-stream"),
            );
        }
        #[cfg(test)]
        let fixture_origin = self.api_root.clone();
        reqwest::Client::builder()
            .default_headers(headers)
            .user_agent(concat!("Portcove/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(self.network_bounds.connect)
            .read_timeout(self.network_bounds.read_idle)
            .redirect(reqwest::redirect::Policy::custom(move |attempt| {
                if attempt.previous().len() >= 5 {
                    return attempt.error("GitHub download redirect limit exceeded");
                }
                // Numeric transfers must not redirect back to a mutable repository URL.
                let allowed = valid_download_origin(attempt.url())
                    && (!numeric_asset || attempt.url().host_str() != Some("github.com"));
                #[cfg(test)]
                let allowed = allowed || same_origin(attempt.url().as_str(), &fixture_origin);
                if allowed {
                    attempt.follow()
                } else {
                    attempt.error("GitHub download redirected outside supported release hosts")
                }
            }))
            .build()
            .map_err(|error| PortcoveError::network(error.to_string()))
    }

    fn require_catalog_asset_url(&self, repository: &str, value: &str) -> Result<()> {
        let url = reqwest::Url::parse(value)
            .map_err(|_| PortcoveError::verification("invalid GitHub release asset URL"))?;
        #[cfg(test)]
        if self.api_root.starts_with("http://127.0.0.1:") && same_origin(value, &self.api_root) {
            return Ok(());
        }
        let prefix = format!("/{repository}/releases/download/");
        if !valid_download_origin(&url)
            || url.host_str() != Some("github.com")
            || !url
                .path()
                .to_ascii_lowercase()
                .starts_with(&prefix.to_ascii_lowercase())
            || url.path().len() <= prefix.len()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(PortcoveError::verification(
                "release asset URL is outside its GitHub repository",
            ));
        }
        Ok(())
    }

    /// An existing numeric repository can acquire a new public path. Check its
    /// current provider identity before accepting asset URLs outside the
    /// authored path. Name-based callers still use only the authored path.
    async fn catalog_repository_for_assets<'a>(
        &self,
        repository: &'a str,
        repository_id: Option<u64>,
        assets: &[GithubAsset],
    ) -> Result<Cow<'a, str>> {
        let check = |name: &str| {
            assets.iter().try_for_each(|asset| {
                self.require_catalog_asset_url(name, &asset.browser_download_url)
            })
        };
        match (check(repository), repository_id) {
            (Ok(()), _) => return Ok(Cow::Borrowed(repository)),
            (Err(error), None) => return Err(error),
            (Err(_), Some(_)) => {}
        }
        let current = self
            .catalog_repository_identity(repository, repository_id)
            .await?;
        check(&current.full_name)?;
        Ok(Cow::Owned(current.full_name))
    }

    pub(super) fn catalog_candidate(
        &self,
        repository: &str,
        release: &GithubRelease,
        asset: &GithubAsset,
    ) -> Result<CatalogDownloadCandidate> {
        self.require_catalog_asset_url(repository, &asset.browser_download_url)?;
        crate::archive::validate_relative_path(&asset.name, false)?;
        if asset.name.contains(['/', '\\'])
            || asset.name.len() > 255
            || asset.name.to_ascii_lowercase().starts_with(".portcove-")
        {
            return Err(PortcoveError::verification(
                "release asset must have a safe single-component filename",
            ));
        }
        crate::archive::validate_download_progress(0, asset.size)?;
        if asset.size == 0
            || release.tag_name.is_empty()
            || release.tag_name.len() > 512
            || release.tag_name.chars().any(char::is_control)
        {
            return Err(PortcoveError::verification(
                "release asset metadata is empty or exceeds its bound",
            ));
        }
        let sha256 = match asset.digest.as_deref() {
            None => None,
            Some(digest) => Some(parse_digest(digest).ok_or_else(|| {
                PortcoveError::verification(
                    "upstream asset digest is malformed or uses an unsupported algorithm",
                )
            })?),
        };
        Ok(CatalogDownloadCandidate {
            release_id: release
                .id
                .filter(|id| *id > 0)
                .ok_or_else(|| PortcoveError::verification("release has no stable ID"))?
                .into(),
            asset_id: asset
                .id
                .filter(|id| *id > 0)
                .ok_or_else(|| PortcoveError::verification("release asset has no stable ID"))?
                .into(),
            release_tag: release.tag_name.clone(),
            release_url: catalog_release_page(repository, &release.tag_name)?,
            name: asset.name.clone(),
            size: asset.size,
            download_url: asset.browser_download_url.clone(),
            sha256,
            can_extract: crate::archive::can_extract_download_archive(&asset.name),
        })
    }

    pub(crate) fn numeric_catalog_asset_url(&self, repository_id: u64, asset_id: u64) -> String {
        format!(
            "{}/repositories/{repository_id}/releases/assets/{asset_id}",
            self.api_root
        )
    }

    fn catalog_download_api_repository(&self, repository: &str, id: Option<u64>) -> String {
        match id {
            Some(id) => format!("{}/repositories/{id}", self.api_root),
            None => format!("{}/repos/{repository}", self.api_root),
        }
    }

    pub(super) async fn release_assets_scoped(
        &self,
        repository: &str,
        release_id: u64,
        scope: Option<&crate::DefinitionAcquisitionScope>,
    ) -> Result<Vec<GithubAsset>> {
        let api_repository = self.catalog_download_api_repository(repository, None);
        self.release_assets_at(&api_repository, release_id, scope)
            .await
    }

    async fn release_assets_at(
        &self,
        api_repository: &str,
        release_id: u64,
        scope: Option<&crate::DefinitionAcquisitionScope>,
    ) -> Result<Vec<GithubAsset>> {
        let root = format!("{api_repository}/releases/{release_id}");
        let mut assets = Vec::new();
        // One page past GitHub's 1,000-asset maximum confirms the end of a full
        // inventory; anything on it exceeds the provider's own bound.
        for page in 1..=GITHUB_ASSET_INVENTORY_PAGE_LIMIT + 1 {
            let url = paginated_url(&root, "assets", page, 100)?;
            let current: Vec<GithubAsset> = match scope {
                Some(scope) => self.scoped_json(&url, scope).await?,
                None => self.get_json(&url).await?,
            };
            if current.len() > 100 || assets.len() + current.len() > ASSET_LIMIT {
                return Err(PortcoveError::verification(
                    "selected release exceeds GitHub's 1,000-asset release inventory",
                ));
            }
            let complete = current.len() < 100;
            assets.extend(current);
            if complete {
                return Ok(assets);
            }
        }
        Err(PortcoveError::verification(
            "selected release asset inventory is incomplete",
        ))
    }

    async fn catalog_release_asset(
        &self,
        repository: &str,
        release_id: u64,
        asset_id: u64,
        repository_id: Option<u64>,
    ) -> Result<(GithubRelease, usize)> {
        if release_id == 0 || asset_id == 0 {
            return Err(PortcoveError::usage(
                "release and asset IDs must be nonzero",
            ));
        }
        // Verify the exact immutable IDs against the configured repository.
        let api_repository = self.catalog_download_api_repository(repository, repository_id);
        let url = format!("{api_repository}/releases/{release_id}");
        let mut release: GithubRelease = self.get_json(&url).await?;
        if release.id != Some(release_id) || release.draft || release.assets.len() > ASSET_LIMIT {
            return Err(PortcoveError::verification(
                "selected release changed or is not a published bounded release",
            ));
        }
        // GitHub embeds only a partial asset collection on some release reads.
        // Sidecar absence is meaningful only after the dedicated collection has
        // been read to its bounded end.
        release.assets = self
            .release_assets_at(&api_repository, release_id, None)
            .await?;
        let mut matching = release
            .assets
            .iter()
            .enumerate()
            .filter(|(_, asset)| asset.id == Some(asset_id));
        let (asset_index, _) = matching.next().ok_or_else(|| {
            PortcoveError::not_found("selected release asset is no longer available")
        })?;
        if matching.next().is_some() {
            return Err(PortcoveError::verification(
                "release repeats the selected asset ID",
            ));
        }
        Ok((release, asset_index))
    }

    pub(crate) async fn catalog_release_notes_url(
        &self,
        repository: &str,
        release_id: u64,
        asset_id: u64,
        repository_id: Option<u64>,
    ) -> Result<(String, Option<String>)> {
        let (release, asset_index) = self
            .catalog_release_asset(repository, release_id, asset_id, repository_id)
            .await?;
        let current_repository = self
            .catalog_repository_for_assets(
                repository,
                repository_id,
                std::slice::from_ref(&release.assets[asset_index]),
            )
            .await?;
        let previous = (!current_repository.eq_ignore_ascii_case(repository))
            .then(|| catalog_release_page(repository, &release.tag_name))
            .transpose()?;
        Ok((
            catalog_release_page(&current_repository, &release.tag_name)?,
            previous,
        ))
    }

    pub(crate) async fn catalog_release_candidate(
        &self,
        repository: &str,
        release_id: u64,
        asset_id: u64,
        repository_id: Option<u64>,
    ) -> Result<CatalogDownloadCandidate> {
        let (release, asset_index) = self
            .catalog_release_asset(repository, release_id, asset_id, repository_id)
            .await?;
        let asset = &release.assets[asset_index];
        let current_repository = self
            .catalog_repository_for_assets(repository, repository_id, &release.assets)
            .await?;
        let mut candidate = self.catalog_candidate(&current_repository, &release, asset)?;
        // Existing bounded sidecar parsing remains the checksum authority. Its
        // requests use the same restricted, unauthenticated release transport.
        let mut guarded = self.clone();
        guarded.download_client = self.catalog_download_client(repository_id.is_some())?;
        let numeric_sidecars = if let Some(repository_id) = repository_id {
            let (_, sidecars) = checksum_sidecars(&release.assets, asset)?;
            Some(
                sidecars
                    .into_iter()
                    .map(|sidecar| {
                        let mut sidecar = sidecar.clone();
                        let id = sidecar.id.filter(|id| *id > 0).ok_or_else(|| {
                            PortcoveError::verification("release checksum asset has no stable ID")
                        })?;
                        sidecar.browser_download_url =
                            self.numeric_catalog_asset_url(repository_id, id);
                        Ok(sidecar)
                    })
                    .collect::<Result<Vec<_>>>()?,
            )
        } else {
            None
        };
        let checksum_assets = numeric_sidecars.as_deref().unwrap_or(&release.assets);
        let sidecar = tokio::time::timeout(
            self.network_bounds.request,
            guarded.checksum_from_sidecar(checksum_assets, asset),
        )
        .await
        .map_err(|_| PortcoveError::network("upstream checksum metadata request timed out"))??;
        if sidecar.is_none()
            && release.assets.iter().any(|other| {
                other
                    .name
                    .eq_ignore_ascii_case(&format!("{}.sha256", asset.name))
            })
        {
            return Err(PortcoveError::verification(
                "upstream supplied a checksum sidecar without a valid SHA-256 for this asset",
            ));
        }
        if let (Some(digest), Some(sidecar)) = (&candidate.sha256, &sidecar)
            && !digest.eq_ignore_ascii_case(sidecar)
        {
            return Err(PortcoveError::verification(
                "upstream asset digest conflicts with its checksum sidecar",
            ));
        }
        candidate.sha256 = candidate.sha256.or(sidecar);
        Ok(candidate)
    }
}

fn catalog_release_page(repository: &str, tag: &str) -> Result<String> {
    if tag.is_empty() || tag.len() > 512 || tag.chars().any(char::is_control) {
        return Err(PortcoveError::verification(
            "release tag is empty or exceeds its bound",
        ));
    }
    let url = format!("https://github.com/{repository}/releases/tag/");
    crate::release_notes::web_url(&url, &[tag])
        .ok_or_else(|| PortcoveError::verification("invalid GitHub release URL"))
}

#[cfg(test)]
#[path = "catalog_download_hold_tests.rs"]
mod hold_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::serve_http;

    fn response(body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    fn history(first: u64, count: u64) -> String {
        serde_json::to_string(&(first..first + count).map(|id| serde_json::json!({
            "id":id,"tag_name":format!("v{id}"),"draft":false,"prerelease":false,"published_at":null,"assets":[]
        })).collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn reviewed_default_keeps_the_channel_and_host_of_the_suggested_download() {
        let hash = "a".repeat(64);
        let listing: crate::PortListing = serde_json::from_value(serde_json::json!({
            "id":"shared-release-fixture","name":"Shared release fixture",
            "summary":"Separate native packages","project_url":"https://github.com/owner/game",
            "release_url":"https://github.com/owner/game/releases","platforms":[],
            "restrictions":[
                {"id":"feed-hold","effect":"hold","operations":["download"],
                 "reason":"package-facts-unresolved","explanation":"Use the reviewed package."},
                {"id":"reviewed","effect":"permit","operations":["download"],"scope":{"artifacts":[
                    {"version":"v3.0","sha256":hash,"asset_name":"game-windows-x64.zip"},
                    {"version":"v2.0","sha256":hash,"asset_name":"game-linux-x64.zip"}
                ]}}
            ]
        }))
        .unwrap();
        let rules = EffectiveRestrictions::listing_only(&listing);
        let scope = GithubCatalogDownloadScope {
            listing_rules: Some((&rules, Platform::LinuxX86_64)),
            ..Default::default()
        };
        let release = |id, tag, prerelease, name: &str| -> GithubRelease {
            serde_json::from_value(serde_json::json!({
                "id":id,"tag_name":tag,"draft":false,"prerelease":prerelease,
                "assets":[{"id":id,"name":name,"size":1,"browser_download_url":"unused",
                           "digest":format!("sha256:{hash}")}]
            }))
            .unwrap()
        };
        let mut releases = [
            release(4, "v4.0-beta", true, "game-linux-x64.zip"),
            release(3, "v3.0", false, "game-windows-x64.zip"),
            release(2, "v2.0", false, "game-linux-x64.zip"),
        ];
        assert_eq!(
            scope
                .select(&releases, ReleaseChannel::Stable, None, |_| true)
                .unwrap()
                .id,
            Some(2)
        );
        // No permit names the preview, so it is held and never recommended
        // (#9627): Preview takes the newest offerable release of either kind.
        assert_eq!(
            scope
                .select(&releases, ReleaseChannel::Beta, None, |_| true)
                .unwrap()
                .id,
            Some(2)
        );
        // A partial signed release is not preferred as explicitly permitted,
        // but v3.0 has no package for this host, so it is not offerable and
        // the newest offerable release stays the default.
        assert_eq!(
            scope
                .select(&releases, ReleaseChannel::Stable, None, |r| r.id != Some(2))
                .unwrap()
                .id,
            Some(2)
        );
        // GitHub can omit inline assets. An omitted inventory is unknown, so the
        // release stays selectable and its own asset request applies the exact
        // file gate. An authoritative empty inventory has nothing to offer.
        let inline = |release: &GithubRelease| !release.assets.is_empty();
        releases[2].assets.clear();
        assert_eq!(
            scope
                .select(&releases, ReleaseChannel::Stable, None, inline)
                .unwrap()
                .id,
            Some(2)
        );
        assert!(
            scope
                .select(&releases, ReleaseChannel::Stable, None, |_| true)
                .is_none()
        );
        releases[1].assets.clear();
        assert_eq!(
            scope
                .select(&releases, ReleaseChannel::Stable, None, inline)
                .unwrap()
                .id,
            Some(3)
        );
        // A partial inventory is never preferred as explicitly permitted: the
        // newest offerable release (v3.0, named by a permit but without a
        // provider digest) is preferred over the digest-permitted v2.0 only
        // while v2.0's inventory is incomplete.
        let partial = [
            serde_json::from_value::<GithubRelease>(serde_json::json!({
                "id":3,"tag_name":"v3.0","draft":false,"prerelease":false,
                "assets":[{"id":3,"name":"game-linux-x64.zip","size":1,
                           "browser_download_url":"unused","digest":null}]
            }))
            .unwrap(),
            release(2, "v2.0", false, "game-linux-x64.zip"),
        ];
        assert_eq!(
            scope
                .select(&partial, ReleaseChannel::Stable, None, |_| true)
                .unwrap()
                .id,
            Some(2)
        );
        assert_eq!(
            scope
                .select(&partial, ReleaseChannel::Stable, None, |r| r.id != Some(2))
                .unwrap()
                .id,
            Some(3)
        );
    }

    #[test]
    fn reviewed_preference_on_preview_takes_either_kind() {
        // A whole-listing hold with permits: v3-beta is permitted by its
        // release name only; v2.0's package is permitted by its digest.
        let hash = "a".repeat(64);
        let listing: crate::PortListing = serde_json::from_value(serde_json::json!({
            "id":"reviewed-preview-fixture","name":"Reviewed preview fixture",
            "summary":"","project_url":"https://github.com/owner/game","platforms":[],
            "restrictions":[
                {"id":"feed-hold","effect":"hold","operations":["download"],
                 "reason":"package-facts-unresolved","explanation":"Use the reviewed package."},
                {"id":"named","effect":"permit","operations":["download"],
                 "scope":{"releases":["v3-beta"]}},
                {"id":"reviewed","effect":"permit","operations":["download"],"scope":{"artifacts":[
                    {"version":"v2.0","sha256":hash,"asset_name":"game-windows-x64.zip"}
                ]}}
            ]
        }))
        .unwrap();
        let rules = EffectiveRestrictions::listing_only(&listing);
        assert!(rules.prefers_reviewed_listing_downloads());
        let scope = GithubCatalogDownloadScope {
            listing_rules: Some((&rules, Platform::WindowsX86_64)),
            ..Default::default()
        };
        let release = |id, tag, prerelease, digest: &str| -> GithubRelease {
            serde_json::from_value(serde_json::json!({
                "id":id,"tag_name":tag,"draft":false,"prerelease":prerelease,
                "assets":[{"id":id,"name":"game-windows-x64.zip","size":1,
                           "browser_download_url":"unused","digest":format!("sha256:{digest}")}]
            }))
            .unwrap()
        };
        let releases = [
            release(3, "v3-beta", true, &"b".repeat(64)),
            release(2, "v2.0", false, &hash),
        ];
        let pick = |channel| {
            scope
                .select(&releases, channel, None, |_| true)
                .map(|release| release.tag_name.as_str())
        };
        // Preview offers the newest permitted release, here the named
        // prerelease above the digest-permitted stable release, as before
        // its prerelease guard was removed (#9702). Stable is unchanged.
        assert_eq!(pick(ReleaseChannel::Beta), Some("v3-beta"));
        assert_eq!(pick(ReleaseChannel::Stable), Some("v2.0"));
    }

    #[test]
    fn preview_offers_the_newest_release_of_either_kind() {
        let release = |id, tag: &str, prerelease| -> GithubRelease {
            serde_json::from_value(serde_json::json!({
                "id":id,"tag_name":tag,"draft":false,"prerelease":prerelease,"assets":[]
            }))
            .unwrap()
        };
        let scope = GithubCatalogDownloadScope::default();
        let select = |releases: &[GithubRelease], channel| {
            scope
                .select(releases, channel, Some("nightly"), |_| true)
                .map(|release| release.tag_name.clone())
        };
        // tmcleroy/cps2recomp (#9702): a newer stable above an older beta.
        let stable_first = [
            release(3, "v2.0.0", false),
            release(2, "v1.6.0-beta.7", true),
            release(1, "v1.5.0", false),
        ];
        assert_eq!(
            select(&stable_first, ReleaseChannel::Beta).unwrap(),
            "v2.0.0"
        );
        assert_eq!(
            select(&stable_first, ReleaseChannel::Stable).unwrap(),
            "v2.0.0"
        );
        // A newer prerelease above a stable stays the Preview offer; Stable
        // never offers a prerelease.
        let beta_first = [
            release(4, "nightly", false),
            release(3, "v2.1.0-beta.1", true),
            release(2, "v2.0.0", false),
        ];
        assert_eq!(
            select(&beta_first, ReleaseChannel::Beta).unwrap(),
            "v2.1.0-beta.1"
        );
        assert_eq!(
            select(&beta_first, ReleaseChannel::Stable).unwrap(),
            "v2.0.0"
        );
        assert_eq!(
            select(&beta_first, ReleaseChannel::Rolling).unwrap(),
            "nightly"
        );
    }

    #[tokio::test]
    async fn the_browse_window_decides_preview_when_it_holds_both_kinds() {
        // The window holds the latest stable release and the latest
        // prerelease, so no older release can change Preview's choice (#9702):
        // Core reads only the window and the offer's assets. The stable
        // release's version is newer.
        let mut window: Vec<serde_json::Value> = serde_json::from_str(&history(1, 10)).unwrap();
        for release in &mut window {
            release["tag_name"] = format!("v{}.0", release["id"]).into();
        }
        window[4]["tag_name"] = "v0.5-beta.1".into();
        window[4]["prerelease"] = true.into();
        let window = serde_json::to_string(&window).unwrap();
        let (root, requests, server) = serve_http(vec![response(&window), response("[]")]);
        let provider = GithubReleaseProvider::with_api_root(root).unwrap();
        let (_, coverage, _, selected) = provider
            .catalog_download_options("owner/game", None, ReleaseChannel::Beta, None, &[])
            .await
            .unwrap();
        assert_eq!(selected, Some(1));
        assert!(!coverage.release_history_complete);
        server.join().unwrap();
        let paths = requests.try_iter().collect::<Vec<_>>();
        assert_eq!(paths.len(), 2);
        assert!(paths[1].contains("/releases/1/assets?"));
    }

    #[tokio::test]
    async fn incomplete_or_failed_history_read_never_becomes_a_preview_default() {
        // Only drafts in the window, so Preview must read the history.
        let drafts = serde_json::to_string(
            &(1..=10)
                .map(|id| {
                    serde_json::json!({
                        "id":id,"tag_name":format!("v{id}"),"draft":true,"prerelease":false,
                        "published_at":null,"assets":[]
                    })
                })
                .collect::<Vec<_>>(),
        )
        .unwrap();
        for failure in ["rate", "network", "bound"] {
            let mut responses = vec![response(&drafts)];
            match failure {
                "rate" => responses.push("HTTP/1.1 403 Forbidden\r\nx-ratelimit-limit: 60\r\nx-ratelimit-remaining: 0\r\nx-ratelimit-reset: 2000000000\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into()),
                "network" => responses.push("HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into()),
                // A long stable history keeps being read; a failure after the
                // former 1,000-release bound is still never a preview fallback.
                _ => {
                    for page in 0..GITHUB_MAX_RELEASE_PAGES { responses.push(response(&history((page * PROVIDER_PAGE_SIZE + 1) as u64, PROVIDER_PAGE_SIZE as u64))); }
                    responses.push("HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into());
                }
            }
            let count = responses.len();
            let (root, requests, server) = serve_http(responses);
            let provider = GithubReleaseProvider::with_api_root(root).unwrap();
            let error = provider
                .catalog_download_options("owner/game", None, ReleaseChannel::Beta, None, &[])
                .await
                .unwrap_err();
            assert_eq!(error.code, crate::ErrorCode::Network, "{failure}: {error}");
            if failure == "rate" {
                assert_eq!(
                    error.details.get("rate_remaining").map(String::as_str),
                    Some("0")
                );
                assert_eq!(
                    error.presentation().presentation_key,
                    "provider_rate_limited"
                );
            }
            server.join().unwrap();
            assert_eq!(requests.try_iter().count(), count);
        }
    }

    #[tokio::test]
    async fn default_download_follows_the_reviewed_desktop_stream() {
        let headers = serde_json::json!([
            {"id":446416764,"tag_name":"baked-pbr-v1","draft":false,"prerelease":false,"assets":[]},
            {"id":443250877,"tag_name":"v0.9.9","draft":false,"prerelease":false,"assets":[]},
            {"id":435773723,"tag_name":"baked-ao-v1","draft":false,"prerelease":false,"assets":[]}
        ]);
        let exclusions = ["baked-ao-".into(), "baked-pbr-".into()];
        for (requested, expected) in [(None, 443250877), (Some(446416764), 446416764)] {
            let (root, requests, server) =
                serve_http(vec![response(&headers.to_string()), response("[]")]);
            let provider = GithubReleaseProvider::with_api_root(root).unwrap();
            let (_, _, summaries, selected) = provider
                .catalog_download_options(
                    "Inkub0/dude",
                    requested,
                    ReleaseChannel::Stable,
                    None,
                    &exclusions,
                )
                .await
                .unwrap();
            assert_eq!(selected, Some(expected));
            assert_eq!(summaries.len(), 3);
            server.join().unwrap();
            let paths = requests.try_iter().collect::<Vec<_>>();
            assert_eq!(paths.len(), 2);
            assert!(paths[1].contains(&format!("/releases/{expected}/assets?")));
        }
    }

    #[tokio::test]
    async fn a_namespaced_listing_browses_its_own_releases_and_refuses_an_unrelated_id() {
        let headers = serde_json::json!([
            {"id":4,"tag_name":"server/v4","draft":false,"prerelease":false,"assets":[]},
            {"id":3,"tag_name":"client/tools/v3","draft":false,"prerelease":false,"assets":[]},
            {"id":2,"tag_name":"client/v2","draft":false,"prerelease":false,"assets":[]},
            {"id":1,"tag_name":"client/v1","draft":false,"prerelease":false,"assets":[]}
        ]);
        let namespace = github_listing_release_namespace(
            "https://github.com/owner/game/releases/tag/client%2Fv1",
        )
        .unwrap();
        let scope = GithubCatalogDownloadScope {
            listing_namespace: namespace.as_deref(),
            ..Default::default()
        };
        for (requested, expected) in [(None, Some(2)), (Some(4), None), (Some(1), Some(1))] {
            let mut responses = vec![response(&headers.to_string())];
            if expected.is_some() {
                responses.push(response("[]"));
            }
            let (root, requests, server) = serve_http(responses);
            let provider = GithubReleaseProvider::with_api_root(root).unwrap();
            let (_, _, summaries, selected) = provider
                .catalog_download_options_window(
                    ("owner/game", None),
                    requested,
                    ReleaseChannel::Stable,
                    None,
                    scope,
                    35,
                )
                .await
                .unwrap();
            assert_eq!(selected, expected);
            assert_eq!(
                summaries
                    .iter()
                    .map(|release| release.tag.as_str())
                    .collect::<Vec<_>>(),
                ["client/v2", "client/v1"]
            );
            server.join().unwrap();
            let paths = requests.try_iter().collect::<Vec<_>>();
            assert_eq!(paths.len(), 1 + usize::from(expected.is_some()));
            if let Some(id) = expected {
                assert!(paths[1].contains(&format!("/releases/{id}/assets?")));
            }
        }
    }

    #[test]
    fn authored_github_release_namespaces_decode_once_and_require_an_exact_route() {
        let root = "https://github.com/owner/game";
        for (route, expected) in [
            ("releases/tag/client%2Fv1", Some("client")),
            ("releases/tag/clie%6Et/platform/v1", Some("client/platform")),
            ("releases/tag/cl+ient%2fv1", Some("cl+ient")),
            ("releases/tag/client%252Fv1", None),
            ("releases/tag/v1", None),
            ("releases", None),
            ("tree/releases/tag/client%2Fv1", None),
        ] {
            let url = format!("{root}/{route}");
            assert_eq!(
                github_listing_release_namespace(&url).unwrap().as_deref(),
                expected
            );
        }
        for route in ["releases/tag/client%XXv1", "releases/tag/client%FF"] {
            assert!(github_listing_release_namespace(&format!("{root}/{route}")).is_err());
        }
    }

    #[tokio::test]
    async fn explicit_historical_selection_never_becomes_channel_latest() {
        let exact = serde_json::json!({"id":500,"tag_name":"chosen-old-build","draft":false,"prerelease":false,"published_at":null,"assets":[]});
        let (root, requests, server) = serve_http(vec![
            response(&history(1, 10)),
            response(&exact.to_string()),
            response("[]"),
        ]);
        let provider = GithubReleaseProvider::with_api_root(root).unwrap();
        let (_, coverage, summaries, selected) = provider
            .catalog_download_options("owner/game", Some(500), ReleaseChannel::Beta, None, &[])
            .await
            .unwrap();
        assert_eq!(selected, Some(500));
        assert_eq!(summaries.last().unwrap().tag, "chosen-old-build");
        assert!(!coverage.release_history_complete);
        server.join().unwrap();
        let paths = requests.try_iter().collect::<Vec<_>>();
        assert_eq!(paths.len(), 3);
        assert!(paths[1].contains("/releases/500 "));
        assert!(paths[2].contains("/releases/500/assets?"));
    }
    #[tokio::test]
    async fn a_larger_window_lists_releases_beyond_the_first_ten() {
        // Twenty-five published releases: the default window shows ten, a
        // 35-release window reads them all and reaches the end of history.
        let (root, requests, server) = serve_http(vec![response(&history(1, 25)), response("[]")]);
        let provider = GithubReleaseProvider::with_api_root(root).unwrap();
        let (_, coverage, summaries, _) = provider
            .catalog_download_options_window(
                ("owner/game", None),
                None,
                ReleaseChannel::Stable,
                None,
                GithubCatalogDownloadScope::default(),
                35,
            )
            .await
            .unwrap();
        server.join().unwrap();
        assert_eq!(summaries.len(), 25);
        assert_eq!(summaries.last().unwrap().tag, "v25");
        assert!(coverage.release_history_complete);
        assert_eq!(coverage.release_limit, 35);
        let paths = requests.try_iter().collect::<Vec<_>>();
        assert!(paths[0].contains("per_page=35"), "{}", paths[0]);
    }

    #[tokio::test]
    async fn a_window_between_page_sizes_never_hides_releases_as_complete() {
        // 150 releases read with a 110-release window: two full-size pages
        // return 150, so 40 lie beyond the window and history is not complete.
        let (root, _requests, server) = serve_http(vec![
            response(&history(1, 100)),
            response(&history(101, 50)),
            response("[]"),
        ]);
        let provider = GithubReleaseProvider::with_api_root(root).unwrap();
        let (_, coverage, summaries, _) = provider
            .catalog_download_options_window(
                ("owner/game", None),
                None,
                ReleaseChannel::Stable,
                None,
                GithubCatalogDownloadScope::default(),
                110,
            )
            .await
            .unwrap();
        server.join().unwrap();
        assert_eq!(summaries.len(), 110);
        assert!(!coverage.release_history_complete);
    }

    #[tokio::test]
    async fn a_selected_release_with_more_than_two_hundred_assets_is_listed_whole() {
        let page = |first: u64, count: u64| {
            let assets = (first..first + count)
                .map(|id| serde_json::json!({
                    "id": id,
                    "name": format!("game-{id}.zip"),
                    "browser_download_url": format!("https://github.com/owner/game/releases/download/v1/game-{id}.zip"),
                    "size": 1
                }))
                .collect::<Vec<_>>();
            response(&serde_json::to_string(&assets).unwrap())
        };
        let (root, _requests, server) = serve_http(vec![
            response(&history(1, 1)),
            page(1, 100),
            page(101, 100),
            page(201, 50),
        ]);
        let provider = GithubReleaseProvider::with_api_root(root).unwrap();
        let (candidates, coverage, _, _) = provider
            .catalog_download_options("owner/game", None, ReleaseChannel::Stable, None, &[])
            .await
            .unwrap();
        server.join().unwrap();
        assert_eq!(candidates.len(), 250);
        assert!(
            candidates
                .iter()
                .any(|candidate| candidate.name == "game-250.zip")
        );
        assert_eq!(coverage.candidate_limit, 1_000);
    }

    #[test]
    fn repository_boundary_does_not_become_a_universal_fetcher() {
        assert_eq!(
            repository_from_url("https://github.com/owner/game/releases").unwrap(),
            "owner/game"
        );
        for url in [
            "http://github.com/owner/game",
            "https://example.com/owner/game",
            "https://user@github.com/owner/game",
            "https://github.com/owner",
            "https://github.com/owner/%2e%2e",
        ] {
            assert!(repository_from_url(url).is_err(), "{url}");
        }
    }

    #[tokio::test]
    async fn personal_project_lookup_requires_a_public_exact_repository_root() {
        let (root, requests, server) = crate::test_http::serve_routed_http(4, |request| {
            let path = request.split_whitespace().nth(1).unwrap();
            let body = match path.strip_prefix('/').unwrap() {
                "repos/Owner/Public" => r#"{"id":42,"full_name":"Owner/Public","private":false}"#,
                "repos/Owner/Private" => r#"{"id":43,"full_name":"Owner/Private","private":true}"#,
                "repos/Owner/Moved" => r#"{"id":42,"full_name":"Owner/Public","private":false}"#,
                "repos/Owner/Unknown" => r#"{"id":44,"full_name":"Owner/Unknown"}"#,
                _ => panic!("the lookup requested something other than repository metadata"),
            };
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        });
        let provider = GithubReleaseProvider::with_api_root(root).unwrap();
        for address in [
            "https://github.com/Owner/Public/releases",
            "https://github.com/Owner/other/../Public",
            "https://github.com/Owner/Public?token=fixture",
            "https://github.com/Owner/Public.git",
        ] {
            assert!(provider.public_catalog_repository(address).await.is_err());
        }
        assert!(requests.try_recv().is_err());
        let identity = provider
            .public_catalog_repository("https://github.com/Owner/Public/")
            .await
            .unwrap();
        assert_eq!(
            (identity.id, identity.full_name.as_str()),
            (42, "Owner/Public")
        );
        for (name, code) in [
            ("Private", crate::ErrorCode::Unsupported),
            ("Moved", crate::ErrorCode::Conflict),
            ("Unknown", crate::ErrorCode::Unsupported),
        ] {
            let address = format!("https://github.com/Owner/{name}");
            let refusal = provider
                .public_catalog_repository(&address)
                .await
                .err()
                .expect("an ineligible repository must be refused");
            assert_eq!(refusal.code, code, "{name}");
        }
        // The fixture sends the request receipt after writing the response.
        server.join().unwrap();
        let sent = requests.try_iter().collect::<Vec<_>>();
        assert_eq!(sent.len(), 4);
        assert!(sent.iter().all(|request| {
            !request.lines().any(|line| {
                line.split_once(':')
                    .is_some_and(|(header, _)| header.eq_ignore_ascii_case("authorization"))
            })
        }));
    }
}
