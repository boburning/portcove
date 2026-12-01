import { launcherModGameScopes, verifyLauncherModGameScope } from "./launcher-mod-game-scope.mts";
import { gitlabReadmeProjects } from "./gitlab-readme-mod-sources.mts";
import {
  isBoundLauncherModPortal,
  launcherModPortalId,
  observedLauncherModPortalPrefix,
} from "./first-party-mod-portal.mts";
import {
  admittedGithubRepositoryId,
  gameBananaPortalPrefix,
  observedModPortalPrefix,
} from "./catalog-authoring.mts";
import { isRecord } from "./runtime-values.mts";
import {
  quiverCuratedByRepository,
  quiverThunderstoreInstructions,
  validateQuiverModSourcesProgress,
} from "./quiver-mod-sources.mts";
import { githubRepository } from "./port-upstream-facts.mts";
import type { ModEcosystemFormat } from "./mod-ecosystems.mts";
import {
  originalGameSection,
  acceptGameBananaSections,
  gameBananaPortal,
  validateGameBananaSectionsProgress,
} from "./gamebanana-port-sections.mts";
import {
  isReadmeModPortal,
  readmeModPortalPrefix,
  readmeModPortals,
  readmeModSubjects,
  readmeProjects,
  validateReadmeModProgress,
  type ReadmeModProgress,
} from "./readme-mod-sources.mts";
import {
  readmeProjectSubject,
  newestBoundReadmeProgress,
  readmeProjectPinConflicts,
  readmeRepositoryPins,
  validateReadmeProjectProgress,
} from "./readme-project-sources.mts";
import { observationHash } from "./upstream-observer.mts";
import { catalogObservationSources, type ObservableSource } from "./catalog-upstream-observer.mts";
import {
  reciprocalModSubjects,
  validateReciprocalModProgress,
} from "./reciprocal-mod-progress.mts";
import {
  launcherModScopes,
  launcherModSubjectBinding,
  launcherModSubjects,
  validateFirstPartyModProgress,
  type FirstPartyModProgress,
} from "./upstream-launcher-mod-progress.mts";
import {
  exactGameBananaId,
  validateModProviderRegistryProgress,
} from "./upstream-mod-provider-registry.mts";
import type { ModProviderRegistryProgress } from "./upstream-mod-provider-registry.mts";

type RegistryCommunity = NonNullable<
  ModProviderRegistryProgress["last_complete"]
>["communities"][number];
type Portal = {
  id: string;
  site: "community_site" | "nexus_mods" | "mod_io" | "mod_db";
  url: string;
  name: string;
  instructions: string;
};

function communityPortal(community: RegistryCommunity): Portal {
  return {
    id: `${observedModPortalPrefix}${community.gamebanana_game}-${community.game_uuid}`,
    site: "community_site",
    url: `https://thunderstore.io/c/${community.community}/`,
    name: "Thunderstore",
    instructions: "Open the community to browse its mods.",
  };
}

function listingPortals(listing: Record<string, unknown>): unknown[] {
  return Array.isArray(listing.mod_portals) ? listing.mod_portals : [];
}

const reciprocalInstructions = "The upstream project links to this Thunderstore community.";

export function isReciprocalModPortal(portal: Portal): boolean {
  return portal.name === "Thunderstore" && portal.instructions === reciprocalInstructions;
}

function reciprocalPortal(repositoryId: number, community: string): Portal {
  return {
    id: launcherModPortalId({ name: "Thunderstore" }, repositoryId),
    site: "community_site",
    url: `https://thunderstore.io/c/${community}/`,
    name: "Thunderstore",
    instructions: reciprocalInstructions,
  };
}

function retainedReciprocalPortal(
  listing: Record<string, unknown>,
  previous: Record<string, unknown> | undefined,
): Portal | undefined {
  if (!previous || previous.id !== listing.id || previous.project_url !== listing.project_url)
    return;
  const observation = previous.upstream_observation;
  if (!isRecord(observation) || observation.provider !== "github") return;
  const repositoryId = observation.repository_id;
  if (typeof repositoryId !== "number" || !Number.isSafeInteger(repositoryId) || repositoryId <= 0)
    return;
  const prior = listingPortals(previous).flatMap((portal) => {
    if (
      !isRecord(portal) ||
      typeof portal.url !== "string" ||
      portal.instructions !== reciprocalInstructions
    )
      return [];
    const community = /^https:\/\/thunderstore\.io\/c\/([a-z0-9]+(?:[-_][a-z0-9]+)*)\/$/u.exec(
      portal.url,
    )?.[1];
    if (!community || community.length > 128) return [];
    const normalized = reciprocalPortal(repositoryId, community);
    return observationHash(portal) === observationHash(normalized) ? [normalized] : [];
  });
  if (prior.length === 1) return prior[0];
}

function isGenerated(portal: unknown): boolean {
  return (
    isRecord(portal) &&
    typeof portal.id === "string" &&
    (portal.id.startsWith(observedModPortalPrefix) ||
      portal.id.startsWith(observedLauncherModPortalPrefix) ||
      portal.id.startsWith(readmeModPortalPrefix) ||
      portal.id.startsWith(gameBananaPortalPrefix))
  );
}

function withoutModPortals(listing: Record<string, unknown>, remove: (portal: unknown) => boolean) {
  const portals = listingPortals(listing);
  const authored = portals.filter((portal) => !remove(portal));
  if (portals.length === authored.length) return listing;
  const result = { ...listing };
  if (authored.length) result.mod_portals = authored;
  else delete result.mod_portals;
  return result;
}

/** Generated browser links are independent of the release observation declaration. */
export function withoutGeneratedModPortals(listing: Record<string, unknown>) {
  return withoutModPortals(listing, isGenerated);
}

export function withoutLauncherAdmissionSeeds(listing: Record<string, unknown>) {
  return withoutModPortals(
    listing,
    (portal) =>
      isRecord(portal) &&
      typeof portal.id === "string" &&
      portal.id.startsWith(observedLauncherModPortalPrefix),
  );
}

/**
 * Derive an optional website for the exact implementation with a reviewed
 * GameBanana identity. An authored exact website or operational binding can
 * establish the identity. The registry's numeric cross-link supplies only a
 * website and requires agreement between every reviewed identity for the port.
 */
export function listingModPortalDefaults(
  catalog: unknown,
  registry: unknown,
  excluded: ReadonlySet<string>,
  now: number,
) {
  const reviewedGameIds = new Map<string, number[]>();
  const boundThunderstore = new Set<string>();
  if (!isRecord(catalog) || !Array.isArray(catalog.ports))
    throw new Error("Mod portal projection requires the canonical operational catalog.");
  for (const port of catalog.ports as unknown[]) {
    if (
      !isRecord(port) ||
      typeof port.id !== "string" ||
      !Array.isArray(port.mod_provider_bindings)
    )
      continue;
    const bindings: unknown[] = port.mod_provider_bindings;
    if (bindings.some((binding) => isRecord(binding) && binding.provider === "thunderstore")) {
      boundThunderstore.add(port.id);
      continue;
    }
    reviewedGameIds.set(
      port.id,
      bindings.flatMap((binding) =>
        isRecord(binding) &&
        binding.provider === "gamebanana" &&
        typeof binding.game_id === "number" &&
        Number.isSafeInteger(binding.game_id) &&
        binding.game_id > 0
          ? [binding.game_id]
          : [],
      ),
    );
  }
  let communities: Map<number, RegistryCommunity[]> | undefined;
  let conflicted: Set<string> | "unknown" | undefined;
  if (registry !== undefined) {
    validateModProviderRegistryProgress(registry, now);
    const progress = registry as ModProviderRegistryProgress;
    conflicted = Array.isArray(progress.identity_conflicts)
      ? new Set(progress.identity_conflicts)
      : progress.identity_conflicts === "unknown" || progress.exception === "identity-changed"
        ? "unknown"
        : undefined;
    if (
      !progress.exception &&
      progress.last_complete &&
      Date.parse(progress.last_complete.expires_at) > now
    ) {
      communities = new Map();
      for (const entry of progress.last_complete.communities) {
        if (entry.listed === false || entry.gamebanana_game === null) continue;
        const matches = communities.get(entry.gamebanana_game) ?? [];
        matches.push(entry);
        communities.set(entry.gamebanana_game, matches);
      }
    }
  }
  return (listing: Record<string, unknown>, previous: Record<string, unknown> | undefined) => {
    if (
      typeof listing.id !== "string" ||
      excluded.has(listing.id) ||
      boundThunderstore.has(listing.id)
    )
      return undefined;
    const authored = listingPortals(withoutLauncherAdmissionSeeds(listing));
    const gameIds = new Set(reviewedGameIds.get(listing.id));
    for (const portal of authored) {
      if (!isRecord(portal) || isGenerated(portal) || portal.site !== "community_site") continue;
      const gameId = exactGameBananaId(portal.url);
      if (gameId !== null) gameIds.add(gameId);
    }
    const [gameId] = gameIds;
    if (
      gameIds.size !== 1 ||
      gameId === undefined ||
      authored.length >= 8 ||
      authored.some(
        (portal) =>
          isRecord(portal) &&
          typeof portal.url === "string" &&
          URL.parse(portal.url)?.hostname === "thunderstore.io",
      )
    )
      return undefined;
    const matches = communities?.get(gameId);
    if (matches?.length === 1 && matches[0]?.listed === true) return communityPortal(matches[0]);
    if (
      previous?.id !== listing.id ||
      // Repository-bound listings keep their identity when the verified
      // canonical repository changes names. Other listings still need
      // the same authored project URL.
      (previous.project_url !== listing.project_url &&
        admittedGithubRepositoryId(listing.id) === undefined) ||
      observationHash(previous.original_game ?? null) !==
        observationHash(listing.original_game ?? null)
    )
      return undefined;
    const prior = listingPortals(previous).filter(
      (portal): portal is Portal =>
        isRecord(portal) &&
        typeof portal.id === "string" &&
        portal.id.startsWith(`${observedModPortalPrefix}${gameId}-`) &&
        portal.site === "community_site" &&
        portal.name === "Thunderstore" &&
        portal.instructions === "Open the community to browse its mods." &&
        typeof portal.url === "string" &&
        /^https:\/\/thunderstore\.io\/c\/[a-z0-9]+(?:[-_][a-z0-9]+)*\/$/u.test(portal.url),
    );
    if (prior.length !== 1) return undefined;
    const retained = prior[0]!;
    if (
      conflicted === "unknown" ||
      conflicted?.has(new URL(retained.url).pathname.split("/")[2] ?? "")
    )
      return undefined;
    // Preserve the published association during outages and while the provider
    // explicitly confirms it among several results. Complete removal withdraws it.
    return communities === undefined ||
      matches?.some(
        (entry) => observationHash(communityPortal(entry)) === observationHash(retained),
      )
      ? retained
      : undefined;
  };
}

/** First-party declarations are implementation-scoped website metadata. */
type ReadmeSubject = ReturnType<typeof readmeModSubjects>[number];
/** How the GitHub README evidence speaks for one listing. */
export type ReadmeProofChoice =
  | { state: "held" }
  | { state: "proof"; subject: ReadmeSubject | null; progress: ReadmeModProgress | undefined };

/**
 * The GitHub README proof that speaks for each listing, from both the
 * release-scope lane and the project-only lane: conflicting identity pins
 * hold the listing, and the newest proof bound to the same repository wins.
 * Undefined means no GitHub README evidence applies.
 */
function readmeProofSelection(
  sources: ObservableSource[],
  ids: Record<string, { repository_id: number | null }>,
  listings: unknown[],
  state: Record<string, unknown> | undefined,
  now: number,
): (listingId: string) => ReadmeProofChoice | undefined {
  const readmeRaw = state?.readme_mod_sources;
  if (readmeRaw !== undefined) validateReadmeModProgress(readmeRaw, now);
  const readmeProgress = readmeRaw;
  const projectReadme = state?.readme_project_sources;
  if (projectReadme !== undefined) validateReadmeProjectProgress(projectReadme, now);
  const projects = readmeProjects(listings, sources);
  const releasePins = readmeRepositoryPins(state?.sources);
  const readmeSubjects = new Map(
    readmeModSubjects(sources, ids, projects).flatMap((subject) =>
      subject.port_ids.map((portId) => [portId, subject] as const),
    ),
  );
  const heldReadmeListings = new Set<string>();
  const separateSubjects = new Map<
    string,
    {
      subject: ReturnType<typeof readmeProjectSubject> | null;
      progress: ReadmeModProgress | null | undefined;
    }
  >();
  for (const [slug, project] of projects) {
    const progress = projectReadme?.[slug];
    if (readmeProjectPinConflicts(releasePins.get(slug), progress?.repository_id)) {
      for (const id of project.port_ids) heldReadmeListings.add(id);
      continue;
    }
    const pinnedId = progress ? progress.repository_id : releasePins.get(slug);
    if (project.releaseScope && (readmeSubjects.has(project.port_ids[0]!) || !progress)) continue;
    if (!progress && pinnedId == null) continue;
    const subject = pinnedId == null ? null : readmeProjectSubject(project, pinnedId);
    for (const id of project.port_ids)
      separateSubjects.set(id, { subject, progress: progress?.progress });
  }
  return (listingId) => {
    if (heldReadmeListings.has(listingId)) return { state: "held" };
    const separate = separateSubjects.get(listingId);
    if (separate)
      return {
        state: "proof",
        subject: separate.subject,
        progress: separate.subject
          ? newestBoundReadmeProgress(
              separate.subject,
              separate.progress,
              readmeProgress?.[String(separate.subject.repository_id)],
            )
          : undefined,
      };
    const subject = readmeSubjects.get(listingId);
    if (subject && (readmeProgress !== undefined || projectReadme !== undefined))
      return {
        state: "proof",
        subject,
        progress: newestBoundReadmeProgress(
          subject,
          readmeProgress?.[String(subject.repository_id)],
          projectReadme?.[subject.slug.toLowerCase()]?.progress,
        ),
      };
    return undefined;
  };
}

/**
 * The GitHub README proof for each listing, chosen exactly as the README
 * website layer chooses it. Undefined without a readable checkpoint.
 */
export function listingReadmeProofs(
  catalog: Record<string, unknown>,
  listings: unknown[],
  checkpoint: unknown,
  now: number,
) {
  const state = isRecord(checkpoint) && isRecord(checkpoint.sources) ? checkpoint : undefined;
  if (!state) return undefined;
  const sources = catalogObservationSources({ ...catalog, listings }).sources;
  const ids: Record<string, { repository_id: number | null }> = {};
  for (const source of sources) {
    const prior = isRecord(state.sources) ? state.sources[source.key] : undefined;
    if (
      isRecord(prior) &&
      Number.isSafeInteger(prior.repository_id) &&
      Number(prior.repository_id) > 0
    )
      ids[source.key] = { repository_id: Number(prior.repository_id) };
  }
  return readmeProofSelection(sources, ids, listings, state, now);
}

export function firstPartyListingModDefaults(
  catalog: Record<string, unknown>,
  listings: unknown[],
  checkpoint: unknown,
  excluded: ReadonlySet<string>,
  now: number,
  /** Reviewed format declarations and their registry wording. */
  modFormats?: {
    declarations: ReadonlyMap<string, readonly string[]>;
    formats: readonly ModEcosystemFormat[];
  },
) {
  const gameScopes = launcherModGameScopes(catalog, listings);
  const sources = catalogObservationSources({ ...catalog, listings }).sources;
  const bindings = new Map<string, Set<string>>();
  for (const port of catalog.ports as unknown[]) {
    if (
      !isRecord(port) ||
      typeof port.id !== "string" ||
      !Array.isArray(port.mod_provider_bindings)
    )
      continue;
    bindings.set(
      port.id,
      new Set(
        port.mod_provider_bindings.flatMap((binding: unknown) =>
          isRecord(binding) && typeof binding.provider === "string" ? [binding.provider] : [],
        ),
      ),
    );
  }
  const state = isRecord(checkpoint) && isRecord(checkpoint.sources) ? checkpoint : undefined;
  const ids: Record<string, { repository_id: number | null }> = {};
  const observedOwners = new Map<number, Set<string>>();
  for (const source of sources) {
    const prior = isRecord(state?.sources) ? state.sources[source.key] : undefined;
    if (
      isRecord(prior) &&
      Number.isSafeInteger(prior.repository_id) &&
      Number(prior.repository_id) > 0
    ) {
      const repositoryId = Number(prior.repository_id);
      ids[source.key] = { repository_id: repositoryId };
      if ((source.provider ?? "github") === "github") {
        const owners = observedOwners.get(repositoryId) ?? new Set<string>();
        for (const port of source.ports) owners.add(port.id);
        observedOwners.set(repositoryId, owners);
      }
    }
  }
  const scopes = launcherModScopes(sources);
  const scopeByPort = new Map(scopes.map((scope) => [scope.port_id, scope]));
  const subjects = new Map(
    launcherModSubjects(sources, ids, scopes, gameScopes).map((subject) => [
      subject.port_id,
      subject,
    ]),
  );
  const raw = state?.launcher_mod_sources;
  if (raw !== undefined) validateFirstPartyModProgress(raw, now);
  const progress = raw as Record<string, FirstPartyModProgress> | undefined;
  const direct = (
    listing: Record<string, unknown>,
    previous: Record<string, unknown> | undefined,
  ): Portal[] => {
    if (typeof listing.id !== "string" || excluded.has(listing.id)) return [];
    const scope = scopeByPort.get(listing.id);
    const gameScope = gameScopes.get(listing.id);
    if (!scope || !gameScope) return [];
    const subject = subjects.get(listing.id);
    if (!subject && ids[scope.source_key]) return [];
    const admittedId = admittedGithubRepositoryId(listing.id);
    const owners = admittedId === undefined ? undefined : observedOwners.get(admittedId);
    if (owners && (owners.size !== 1 || !owners.has(listing.id))) return [];
    const entry = progress?.[listing.id];
    const authored = listingPortals(withoutLauncherAdmissionSeeds(listing));
    const blocked = new Set(bindings.get(listing.id));
    for (const portal of authored) {
      if (!isRecord(portal) || typeof portal.url !== "string") continue;
      const host = URL.parse(portal.url)?.hostname;
      if (host === "thunderstore.io" || host === "gamebanana.com") blocked.add(host.split(".")[0]!);
    }
    const provider = (portal: { name: string }) =>
      portal.name === "Thunderstore" ? "thunderstore" : "gamebanana";
    let sharedRenamePortals: readonly Pick<Portal, "name" | "url">[] | undefined;
    if (entry && !subject) {
      // A renamed source may lack a current checkpoint. Keep only authenticated
      // prior websites under the same admitted ID, and honor explicit absence.
      const result = entry.last_complete?.result;
      const verified = result && verifyLauncherModGameScope(result, gameScope);
      if (
        admittedId === undefined ||
        !previous ||
        entry.outcome === "held" ||
        verified?.state === "absent" ||
        verified?.state === "held" ||
        (result?.state === "observed" && result.repository_id !== admittedId)
      )
        return [];
      if (gameScope.sharedEditionBinding) {
        if (
          verified?.state !== "observed" ||
          entry.binding !==
            launcherModSubjectBinding(
              listing.id,
              admittedId,
              scope.original_game,
              gameScope.sharedEditionBinding,
            )
        )
          return [];
        sharedRenamePortals = verified.mod_portals;
      }
    }
    if (entry && subject) {
      if (entry.binding !== subject.binding) return [];
      const result = entry.last_complete?.result;
      if (entry.outcome !== "unavailable" || result) {
        if (result?.state !== "observed" || result.repository_id !== subject.repository_id)
          return [];
        const verified = verifyLauncherModGameScope(result, gameScope);
        if (verified.state === "held") return [];
        if (verified.state === "observed" && entry.reason !== "game-input-scope-unproven")
          return verified.mod_portals
            .filter((portal) => !blocked.has(provider(portal)))
            .slice(0, 8 - authored.length)
            .map((portal) => ({
              ...portal,
              site: "community_site",
              id: launcherModPortalId(portal, result.repository_id),
            }));
      }
    }
    // A readable checkpoint must substantiate current shared codes. If the
    // entire checkpoint is unavailable, fall back to the previously signed
    // source under the unchanged game, edition and repository checks below.
    if (gameScope.sharedEditionBinding && state && !sharedRenamePortals) return [];
    const expectedId = subject?.repository_id ?? admittedId;
    if (
      previous?.id !== listing.id ||
      (previous.project_url !== listing.project_url && admittedId === undefined) ||
      observationHash(previous.original_game ?? null) !==
        observationHash(listing.original_game ?? null)
    )
      return [];
    const retained: Portal[] = [];
    for (const portal of listingPortals(previous)) {
      if (!isBoundLauncherModPortal(portal, expectedId)) continue;
      if (
        sharedRenamePortals &&
        !sharedRenamePortals.some(
          (source) => source.name === portal.name && source.url === portal.url,
        )
      )
        continue;
      const providerId = provider(portal);
      if (blocked.has(providerId)) continue;
      blocked.add(providerId);
      retained.push(portal);
    }
    return retained.slice(0, 8 - authored.length);
  };
  const registry = state?.mod_provider_registry;
  if (registry !== undefined) validateModProviderRegistryProgress(registry, now);
  const registryProgress = registry as ModProviderRegistryProgress | undefined;
  const reciprocalProgress = state?.reciprocal_mod_sources;
  if (reciprocalProgress !== undefined) validateReciprocalModProgress(reciprocalProgress, now);
  const reciprocalSubjects = new Map(
    reciprocalModSubjects(sources, ids, registryProgress).subjects.map((entry) => [
      entry.port_id,
      entry,
    ]),
  );
  const designated = (
    listing: Record<string, unknown>,
    previous: Record<string, unknown> | undefined,
  ): Portal[] => {
    const generated = direct(listing, previous);
    if (
      typeof listing.id !== "string" ||
      excluded.has(listing.id) ||
      bindings.get(listing.id)?.has("thunderstore") ||
      generated.some(({ name }) => name === "Thunderstore")
    )
      return generated;
    const authored = listingPortals(withoutLauncherAdmissionSeeds(listing));
    if (
      authored.length + generated.length >= 8 ||
      authored.some(
        (portal) =>
          isRecord(portal) &&
          typeof portal.url === "string" &&
          URL.parse(portal.url)?.hostname === "thunderstore.io",
      )
    )
      return generated;

    const retained = retainedReciprocalPortal(listing, previous);
    if (!state) return retained ? [...generated, retained] : generated;
    const subject = reciprocalSubjects.get(listing.id);
    const entry = reciprocalProgress?.[listing.id];
    const proof = entry?.last_success?.proof;
    if (
      !subject ||
      !entry ||
      entry.binding !== subject.binding ||
      !proof ||
      proof.repository_id !== subject.repository_id ||
      proof.community !== subject.community ||
      (subject.document.path === null
        ? !/^README\.md$/iu.test(proof.path)
        : subject.document.path !== proof.path)
    )
      return generated;
    const next = reciprocalPortal(subject.repository_id, subject.community);
    const registryExpires = registryProgress?.last_complete?.expires_at;
    if (
      (entry.outcome === "observed" &&
        Date.parse(entry.next_due_at) > now &&
        registryProgress?.exception === null &&
        registryExpires !== undefined &&
        Date.parse(registryExpires) > now) ||
      (retained && observationHash(retained) === observationHash(next))
    )
      return [...generated, next];
    return generated;
  };

  const readmeRaw = state?.readme_mod_sources;
  if (readmeRaw !== undefined) validateReadmeModProgress(readmeRaw, now);
  const readmeProgress = readmeRaw;
  const projectReadme = state?.readme_project_sources;
  if (projectReadme !== undefined) validateReadmeProjectProgress(projectReadme, now);
  const gitlabReadme = state?.readme_gitlab_projects;
  if (gitlabReadme !== undefined) validateReadmeProjectProgress(gitlabReadme, now, "gitlab");
  const gitlabPins = readmeRepositoryPins(state?.sources, "gitlab");
  const gitlabSubjects = new Map(
    [...gitlabReadmeProjects(listings)].flatMap(([slug, project]) => {
      const row = gitlabReadme?.[slug];
      const pin = gitlabPins.get(slug);
      const id = !readmeProjectPinConflicts(pin, row?.repository_id) ? row?.repository_id : null;
      return project.port_ids.map(
        (portId) =>
          [
            portId,
            id == null
              ? []
              : readmeModPortals(
                  readmeProjectSubject(project, id),
                  row?.progress ?? undefined,
                  now,
                ),
          ] as const,
      );
    }),
  );
  const readmeProof = readmeProofSelection(sources, ids, listings, state, now);
  // Sources the port's definition already offers. Core matches those by ID
  // only, so the same page must not arrive twice under another ID.
  const declared = new Map<string, { urls: Set<string>; hosts: Set<string> }>();
  for (const port of catalog.ports as unknown[]) {
    if (!isRecord(port) || typeof port.id !== "string" || !Array.isArray(port.mod_sources))
      continue;
    const urls = new Set<string>();
    const hosts = new Set<string>();
    for (const entry of port.mod_sources as unknown[]) {
      const source = isRecord(entry) && isRecord(entry.source) ? entry.source : undefined;
      if (!source) continue;
      if (source.kind === "quaddicted") hosts.add("www.quaddicted.com");
      if (typeof source.url === "string") urls.add(comparableUrl(source.url));
    }
    declared.set(port.id, { urls, hosts });
  }
  const readmeLayer = (
    listing: Record<string, unknown>,
    previous: Record<string, unknown> | undefined,
  ): Portal[] => {
    const generated = designated(listing, previous);
    if (typeof listing.id !== "string" || excluded.has(listing.id)) return generated;
    const authored = listingPortals(withoutLauncherAdmissionSeeds(listing));
    const room = 8 - authored.length - generated.length;
    if (room <= 0) return generated;
    let candidates: Portal[];
    const chosen = readmeProof(listing.id);
    const gitlab = gitlabSubjects.get(listing.id);
    if (gitlab && gitlabReadme !== undefined) {
      candidates = gitlab;
    } else if (chosen?.state === "held") {
      candidates = [];
    } else if (chosen?.state === "proof") {
      candidates = chosen.subject ? readmeModPortals(chosen.subject, chosen.progress, now) : [];
    } else if (state && readmeProgress !== undefined && gitlab === undefined) {
      candidates = [];
    } else {
      // Without a readable checkpoint, keep only what was already signed for
      // this same listing, project and original game.
      candidates =
        previous?.id === listing.id &&
        previous.project_url === listing.project_url &&
        observationHash(previous.original_game ?? null) ===
          observationHash(listing.original_game ?? null)
          ? listingPortals(previous).filter(isReadmeModPortal)
          : [];
    }
    if (!candidates.length) return generated;
    const taken = new Set<string>();
    const providers = new Set(bindings.get(listing.id));
    const definition = declared.get(listing.id);
    for (const portal of [...authored, ...generated]) {
      if (!isRecord(portal) || typeof portal.url !== "string") continue;
      taken.add(comparableUrl(portal.url));
      const host = URL.parse(portal.url)?.hostname;
      if (host === "thunderstore.io" || host === "gamebanana.com")
        providers.add(host.split(".")[0]!);
    }
    const additions: Portal[] = [];
    for (const portal of candidates) {
      const url = comparableUrl(portal.url);
      const host = URL.parse(portal.url)?.hostname ?? "";
      // One browsing provider community per listing: an authored, bound or
      // otherwise generated community for that provider takes priority.
      const provider =
        host === "thunderstore.io" ? "thunderstore" : host === "gamebanana.com" ? "gamebanana" : "";
      if (
        taken.has(url) ||
        (provider && providers.has(provider)) ||
        definition?.urls.has(url) ||
        definition?.hosts.has(host)
      )
        continue;
      taken.add(url);
      if (provider) providers.add(provider);
      additions.push(portal);
      if (additions.length === room) break;
    }
    return additions.length ? [...generated, ...additions] : generated;
  };

  // GameBanana sections that exactly identify a listing, and the Thunderstore
  // community the registry links to that same section.
  const sectionsRaw = state?.gamebanana_sections;
  if (sectionsRaw !== undefined) validateGameBananaSectionsProgress(sectionsRaw, now);
  const sectionsComplete =
    sectionsRaw?.last_complete && Date.parse(sectionsRaw.last_complete.expires_at) > now
      ? sectionsRaw.last_complete
      : undefined;
  const acceptedSections = sectionsComplete
    ? acceptGameBananaSections(
        sectionsComplete.sections,
        listings.filter((entry): entry is Record<string, unknown> => isRecord(entry)),
      )
    : new Map<string, { id: number }>();
  const registryComplete =
    registryProgress?.exception === null &&
    registryProgress.identity_conflicts !== "unknown" &&
    registryProgress.last_complete &&
    Date.parse(registryProgress.last_complete.expires_at) > now
      ? registryProgress.last_complete
      : undefined;
  const boundGameBananaGames = new Map<string, number[]>();
  for (const port of catalog.ports as unknown[]) {
    if (
      !isRecord(port) ||
      typeof port.id !== "string" ||
      !Array.isArray(port.mod_provider_bindings)
    )
      continue;
    boundGameBananaGames.set(
      port.id,
      port.mod_provider_bindings.flatMap((binding: unknown) =>
        isRecord(binding) &&
        binding.provider === "gamebanana" &&
        Number.isSafeInteger(binding.game_id)
          ? [Number(binding.game_id)]
          : [],
      ),
    );
  }
  const registryConflicts = new Set(
    Array.isArray(registryProgress?.identity_conflicts) ? registryProgress.identity_conflicts : [],
  );
  const formatsById = new Map((modFormats?.formats ?? []).map((format) => [format.id, format]));
  // A port that states it loads an emulator mod format reaches the original
  // game's section, where that emulator community publishes those mods.
  const formatSectionPortal = (listing: Record<string, unknown>): Portal | undefined => {
    if (typeof listing.id !== "string") return undefined;
    // A repository-exact Quiver curation outranks a match by original title.
    let repository: string | undefined;
    try {
      repository =
        typeof listing.project_url === "string"
          ? githubRepository(listing.project_url)?.toLowerCase()
          : undefined;
    } catch {
      repository = undefined;
    }
    // Only where the Quiver layer applies it: a repository that one listing owns.
    if (repository && repositoryOwners.get(repository) === 1 && curated.get(repository)?.gamebanana)
      return undefined;
    const format = (modFormats?.declarations.get(listing.id) ?? [])
      .map((id) => formatsById.get(id))
      .find((entry) => entry !== undefined);
    const original = format
      ? originalGameSection(sectionsComplete, listing.original_game_title)
      : undefined;
    return format && original
      ? { ...gameBananaPortal(original.id), instructions: format.instructions }
      : undefined;
  };
  const speaksForGameBanana = (
    listing: Record<string, unknown>,
    authored: unknown[],
    generated: Portal[],
  ) =>
    [...authored, ...generated].some(
      (entry) =>
        isRecord(entry) &&
        typeof entry.url === "string" &&
        URL.parse(entry.url)?.hostname === "gamebanana.com",
    ) ||
    (typeof listing.id === "string" &&
      ((boundGameBananaGames.get(listing.id)?.length ?? 0) > 0 ||
        [...(declared.get(listing.id)?.urls ?? [])].some((url) =>
          url.startsWith("gamebanana.com/"),
        )));
  const gameBananaLayer = (
    listing: Record<string, unknown>,
    previous: Record<string, unknown> | undefined,
  ): Portal[] => {
    const generated = readmeLayer(listing, previous);
    if (typeof listing.id !== "string" || excluded.has(listing.id)) return generated;
    const authored = listingPortals(withoutLauncherAdmissionSeeds(listing));
    let room = 8 - authored.length - generated.length;
    if (room <= 0) return generated;
    const providers = new Set(bindings.get(listing.id));
    const definition = declared.get(listing.id);
    for (const portal of [...authored, ...generated]) {
      if (!isRecord(portal) || typeof portal.url !== "string") continue;
      const host = URL.parse(portal.url)?.hostname;
      if (host === "thunderstore.io" || host === "gamebanana.com")
        providers.add(host.split(".")[0]!);
    }
    const additions: Portal[] = [];
    if (!state) {
      // Without a readable checkpoint, keep only identical signed sections for
      // the same listing, project and original game.
      if (
        previous?.id === listing.id &&
        previous.project_url === listing.project_url &&
        observationHash(previous.original_game ?? null) ===
          observationHash(listing.original_game ?? null) &&
        !providers.has("gamebanana")
      )
        for (const portal of listingPortals(previous)) {
          const id =
            isRecord(portal) && typeof portal.id === "string"
              ? /^obs-gb-([1-9]\d{0,9})$/u.exec(portal.id)?.[1]
              : undefined;
          const retained = id
            ? [
                gameBananaPortal(Number(id)),
                ...(modFormats?.declarations.get(String(listing.id)) ?? []).flatMap((format) => {
                  const entry = formatsById.get(format);
                  return entry
                    ? [{ ...gameBananaPortal(Number(id)), instructions: entry.instructions }]
                    : [];
                }),
              ].find((candidate) => observationHash(candidate) === observationHash(portal))
            : undefined;
          if (retained) {
            additions.push(retained);
            break;
          }
        }
      return additions.length && room > 0 ? [...generated, ...additions] : generated;
    }
    const section = acceptedSections.get(listing.id);
    if (!section) {
      const portal = formatSectionPortal(listing);
      if (!portal || room <= 0 || speaksForGameBanana(listing, authored, generated))
        return generated;
      return [...generated, portal];
    }
    const portal = gameBananaPortal(section.id);
    const sectionUrl = comparableUrl(portal.url);
    // The section is this listing's GameBanana identity only when no other
    // GameBanana game already speaks for it.
    const existing = [...authored, ...generated].flatMap((entry) =>
      isRecord(entry) &&
      typeof entry.url === "string" &&
      URL.parse(entry.url)?.hostname === "gamebanana.com"
        ? [comparableUrl(entry.url)]
        : [],
    );
    // A definition source naming a GameBanana game also speaks for the listing.
    for (const url of definition?.urls ?? [])
      if (url.startsWith("gamebanana.com/")) existing.push(url);
    const boundGames = boundGameBananaGames.get(listing.id) ?? [];
    const sameIdentity =
      existing.every((url) => url === sectionUrl) && boundGames.every((id) => id === section.id);
    if (!sameIdentity) return generated;
    if (!existing.length && !boundGames.length && !definition?.urls.has(sectionUrl) && room > 0) {
      additions.push(portal);
      room--;
    }
    const linked = registryComplete?.communities.filter(
      (entry) =>
        entry.gamebanana_game === section.id &&
        entry.listed === true &&
        !registryConflicts.has(entry.community),
    );
    const community = linked?.length === 1 ? communityPortal(linked[0]!) : undefined;
    if (
      community &&
      !providers.has("thunderstore") &&
      !definition?.urls.has(comparableUrl(community.url)) &&
      room > 0
    )
      additions.push(community);
    return additions.length ? [...generated, ...additions] : generated;
  };

  // Mod sources Quiver Launcher's catalog curates for the exact repository a
  // listing names. They fill only providers that nothing else has supplied.
  const quiverRaw = state?.quiver_mod_sources;
  if (quiverRaw !== undefined) validateQuiverModSourcesProgress(quiverRaw, now);
  const quiverComplete =
    quiverRaw?.last_complete && Date.parse(quiverRaw.last_complete.expires_at) > now
      ? quiverRaw.last_complete
      : undefined;
  const curated = quiverCuratedByRepository(quiverComplete?.apps ?? []);
  const repositoryIds = new Map<string, number>();
  for (const source of sources) {
    const id = ids[source.key]?.repository_id;
    if ((source.provider ?? "github") === "github" && id)
      repositoryIds.set(source.repository.toLowerCase(), id);
  }
  const repositoryOwners = new Map<string, number>();
  for (const entry of listings) {
    if (!isRecord(entry) || typeof entry.project_url !== "string") continue;
    let owner: string | undefined;
    try {
      owner = githubRepository(entry.project_url)?.toLowerCase();
    } catch {
      owner = undefined;
    }
    if (owner) repositoryOwners.set(owner, (repositoryOwners.get(owner) ?? 0) + 1);
  }
  const quiverThunderstore = (repositoryId: number, community: string): Portal => ({
    id: launcherModPortalId({ name: "Thunderstore" }, repositoryId),
    site: "community_site",
    name: "Thunderstore",
    url: `https://thunderstore.io/c/${community}/`,
    instructions: quiverThunderstoreInstructions,
  });
  return (
    listing: Record<string, unknown>,
    previous: Record<string, unknown> | undefined,
  ): Portal[] => {
    const generated = gameBananaLayer(listing, previous);
    if (typeof listing.id !== "string" || excluded.has(listing.id)) return generated;
    const authored = listingPortals(withoutLauncherAdmissionSeeds(listing));
    let room = 8 - authored.length - generated.length;
    if (room <= 0) return generated;
    const providers = new Set(bindings.get(listing.id));
    const definition = declared.get(listing.id);
    for (const portal of [...authored, ...generated]) {
      if (!isRecord(portal) || typeof portal.url !== "string") continue;
      const host = URL.parse(portal.url)?.hostname;
      if (host === "thunderstore.io" || host === "gamebanana.com")
        providers.add(host.split(".")[0]!);
    }
    for (const url of definition?.urls ?? [])
      for (const provider of ["thunderstore", "gamebanana"])
        if (url.startsWith(`${provider}.`)) providers.add(provider);
    const additions: Portal[] = [];
    if (!state) {
      // Without a readable checkpoint, keep only an identical signed community
      // for the same listing, project and original game.
      if (
        !providers.has("thunderstore") &&
        previous?.id === listing.id &&
        previous.project_url === listing.project_url &&
        observationHash(previous.original_game ?? null) ===
          observationHash(listing.original_game ?? null)
      )
        for (const portal of listingPortals(previous)) {
          const match =
            isRecord(portal) &&
            typeof portal.id === "string" &&
            typeof portal.url === "string" &&
            portal.instructions === quiverThunderstoreInstructions
              ? {
                  id: /^obs-gh-thunderstore-([1-9]\d{0,15})$/u.exec(portal.id)?.[1],
                  community:
                    /^https:\/\/thunderstore\.io\/c\/([a-z0-9]+(?:[-_][a-z0-9]+)*)\/$/u.exec(
                      portal.url,
                    )?.[1],
                }
              : undefined;
          if (match?.id && match.community) {
            const retained = quiverThunderstore(Number(match.id), match.community);
            if (observationHash(retained) === observationHash(portal)) additions.push(retained);
            break;
          }
        }
      return additions.length && room > 0 ? [...generated, ...additions] : generated;
    }
    let slug: string | undefined;
    try {
      slug =
        typeof listing.project_url === "string"
          ? githubRepository(listing.project_url)?.toLowerCase()
          : undefined;
    } catch {
      slug = undefined;
    }
    // A curation describes one app. A repository behind several listings can
    // serve games the curated section does not, so it applies to none of them.
    const chosen = slug && repositoryOwners.get(slug) === 1 ? curated.get(slug) : undefined;
    if (!chosen) return generated;
    if (chosen.gamebanana && !providers.has("gamebanana") && room > 0) {
      const portal = gameBananaPortal(chosen.gamebanana);
      if (!definition?.urls.has(comparableUrl(portal.url))) {
        additions.push(portal);
        room--;
      }
    }
    const repositoryId = slug ? repositoryIds.get(slug) : undefined;
    if (chosen.thunderstore && repositoryId && !providers.has("thunderstore") && room > 0)
      additions.push(quiverThunderstore(repositoryId, chosen.thunderstore));
    return additions.length ? [...generated, ...additions] : generated;
  };
}

function comparableUrl(value: string) {
  const url = URL.parse(value);
  if (!url) return value;
  return `${url.hostname.toLowerCase().replace(/^www\./u, "")}${url.pathname.replace(/\/+$/u, "")}`;
}
