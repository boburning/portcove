// Mod sources a port's own upstream project designates in its README.
//
// The README of the exact repository a listing names as its project is the
// project's own statement about where its mods live. Each accepted destination
// records the rule that accepted it and the README blob it came from. This is
// descriptive website metadata: it never grants browsing, inspection or
// installation beyond what Core already derives from the URL.
import { createHash } from "node:crypto";
import type { ObservableSource } from "./catalog-upstream-observer.mts";
import { readmeModPortalPrefix } from "./catalog-authoring.mts";
import {
  committedModSupportStatements,
  findModSupportStatements,
  maximumRepositoryStatements,
  statementDigestsByRepository,
  type ModSupportStatementRegistry,
} from "./mod-support-statements.mts";
import { usesScummvmEngine } from "./catalog-route-holds.mts";
import { githubRepository } from "./port-upstream-facts.mts";
import { isRecord } from "./runtime-values.mts";
import { observationHash } from "./upstream-observer.mts";

export const readmeModSourcePolicy = "github-readme-mod-sources/1";
export { readmeModPortalPrefix };
const maximumDestinations = 6;
const maximumReadmeBytes = 256 * 1024;

export const readmeModRules = [
  // A provider's game or community page.
  "provider-community",
  // A package or mod page whose URL names its provider community.
  "provider-item-community",
  // A GitHub repository whose name says it collects mods, linked in mod context.
  "project-collection",
  // The project's own wiki page for mods.
  "project-wiki",
  // A mods or add-ons page on another website, linked in mod context.
  "project-mods-page",
] as const;
export type ReadmeModRule = (typeof readmeModRules)[number];
type Site = "nexus_mods" | "mod_io" | "mod_db" | "community_site";

export interface ReadmeModDestination {
  rule: ReadmeModRule;
  site: Site;
  name: string;
  url: string;
}

const providerIds = [
  "thunderstore",
  "gamebanana",
  "nexus",
  "moddb",
  "modio",
  "workshop",
  "quaddicted",
] as const;
type ProviderId = (typeof providerIds)[number];

interface ReadmeModAmbiguity {
  provider: ProviderId;
  /** A pair of validated links is enough to show why the provider did not resolve. */
  urls: [string, string];
}

export const readmeModInstructions = {
  port: "The upstream project links here for mods. Check that a mod supports this port before you use it.",
  engine:
    "The upstream engine project links here for mods. Check that a mod supports this game before you use it.",
} as const;

export type ReadmeModObservation =
  | { state: "unavailable"; reason: string; retry_after?: string }
  | { state: "held"; reason: string }
  | {
      state: "observed";
      repository_id: number;
      path: string;
      blob: string;
      destinations: ReadmeModDestination[];
      /** Absent in legacy proofs, which did not distinguish ambiguity from absence. */
      ambiguities?: ReadmeModAmbiguity[];
      /**
       * Each reviewed mod support statement for this repository and the line
       * it is on, or null when the README no longer contains it. Absent when
       * the repository has no reviewed statement.
       */
      statements?: ReadmeModStatement[];
    };

export interface ReadmeModStatement {
  sha256: string;
  line: number | null;
}

let committedDigests: Map<string, string[]> | undefined;
/** Reviewed statement digests for one GitHub repository; see mod-support-statements.mts. */
export function readmeStatementDigests(slug: string, provider?: "gitlab") {
  if (provider === "gitlab") return [];
  committedDigests ??= statementDigestsByRepository(committedModSupportStatements());
  return committedDigests.get(slug.toLowerCase()) ?? [];
}

type Proof = Extract<ReadmeModObservation, { state: "observed" }>;

export interface ReadmeModProgress {
  binding: string;
  last_attempt_at: string;
  outcome: ReadmeModObservation["state"];
  reason: string | null;
  next_due_at: string;
  last_success: { observed_at: string; proof: Proof } | null;
}

export interface ReadmeModSubject {
  repository_id: number;
  slug: string;
  provider?: "gitlab";
  /** Every listing whose project is this exact repository. */
  port_ids: string[];
  binding: string;
}

// Sections that credit or license work describe where code came from, not
// where players get mods for this port.
const excludedSection =
  /credit|acknowledg|thank|licen[cs]e|attribution|third[- ]?party|contributor|legal|disclaimer|copyright|inspired|based on|prior art|related project|similar project|see also/iu;
const modContext = /\bmod(?:s|ding|ders?|ded)?\b|\badd-?ons?\b|\bworkshop\b/iu;
const nexusReserved = new Set([
  "about",
  "app",
  "collections",
  "contact",
  "core",
  "docs",
  "games",
  "images",
  "modding",
  "mods",
  "news",
  "next",
  "premium",
  "search",
  "support",
  "users",
  "videos",
]);
const linkDenylist = new Set([
  "discord.gg",
  "discord.com",
  "www.youtube.com",
  "youtube.com",
  "youtu.be",
  "drive.google.com",
  "docs.google.com",
  "mega.nz",
  "www.mediafire.com",
  "www.reddit.com",
  "reddit.com",
  "twitter.com",
  "x.com",
  "www.patreon.com",
  "ko-fi.com",
]);
const providerHost =
  /(?:^|\.)(?:gamebanana\.com|thunderstore\.io|nexusmods\.com|moddb\.com|mod\.io|steamcommunity\.com|quaddicted\.com)$/u;
const slug = /^[a-z0-9]+(?:[-_][a-z0-9]+)*$/u;
const pageSegment = /^[A-Za-z0-9][A-Za-z0-9_.-]{0,95}$/u;

type Candidate = ReadmeModDestination & { provider?: ProviderId; key: string };

/** Classify one link. `subject` is the README's own repository slug. */
export function classifyReadmeModLink(
  raw: string,
  context: { modContext: boolean; subject: string; provider?: "gitlab" | undefined },
): Candidate | undefined {
  const url = URL.parse(raw);
  if (!url || url.username || url.password || url.port) return;
  const host = url.hostname.toLowerCase();
  const path = url.pathname.replace(/\/+$/u, "").split("/").slice(1);
  if (path.some((part) => part === "." || part === ".." || part.includes("%"))) return;
  const secure = url.protocol === "https:";
  if (!secure && url.protocol !== "http:") return;

  const provider = (
    site: Site,
    name: string,
    providerId: ProviderId,
    key: string,
    href: string,
    rule: ReadmeModRule = "provider-community",
  ): Candidate => ({ rule, site, name, url: href, provider: providerId, key });
  if (host === "thunderstore.io" && path[0] === "c" && path[1]) {
    const community = path[1].toLowerCase();
    if (!slug.test(community) || community.length > 128) return;
    const href = `https://thunderstore.io/c/${community}/`;
    if (path.length === 2)
      return provider("community_site", "Thunderstore", "thunderstore", community, href);
    if (path[2] === "p" && path.length >= 4 && context.modContext)
      return provider(
        "community_site",
        "Thunderstore",
        "thunderstore",
        community,
        href,
        "provider-item-community",
      );
    return;
  }
  if (host === "gamebanana.com") {
    const game =
      path[0] === "games" && path.length === 2
        ? path[1]
        : path[0] === "mods" && path[1] === "games" && path.length === 3
          ? path[2]
          : undefined;
    if (game && /^[1-9]\d{0,9}$/u.test(game))
      return provider(
        "community_site",
        "GameBanana",
        "gamebanana",
        game,
        `https://gamebanana.com/games/${game}`,
      );
    return;
  }
  if (host === "www.nexusmods.com" || host === "nexusmods.com") {
    let game: string | undefined;
    let rule: ReadmeModRule = "provider-community";
    if (path[0] === "games" && (path.length === 2 || (path.length === 3 && path[2] === "mods")))
      game = path[1];
    else if (path[0] && !nexusReserved.has(path[0].toLowerCase())) {
      if (path.length === 1 || (path.length === 2 && path[1] === "mods")) game = path[0];
      else if (
        context.modContext &&
        path.length === 3 &&
        path[1] === "mods" &&
        /^[1-9]\d*$/u.test(path[2]!)
      ) {
        game = path[0];
        rule = "provider-item-community";
      }
    }
    if (game && /^[a-z0-9]{1,64}$/u.test(game))
      return provider(
        "nexus_mods",
        "Nexus Mods",
        "nexus",
        game,
        `https://www.nexusmods.com/games/${game}/mods`,
        rule,
      );
    return;
  }
  if (host === "www.moddb.com" || host === "moddb.com") {
    const game = path[1]?.toLowerCase();
    if (
      path[0] === "games" &&
      game &&
      slug.test(game) &&
      game.length <= 96 &&
      (path.length === 2 ||
        (path.length === 3 && ["mods", "addons", "downloads"].includes(path[2]!)))
    )
      return provider(
        "mod_db",
        "Mod DB",
        "moddb",
        game,
        `https://www.moddb.com/games/${game}/mods`,
      );
    return;
  }
  if (host === "mod.io" || host.endsWith(".mod.io")) {
    const label = host === "mod.io" ? undefined : host.slice(0, -".mod.io".length);
    const game =
      host === "mod.io"
        ? path[0] === "g" && (path.length === 2 || (path.length === 3 && path[2] === "m"))
          ? path[1]
          : undefined
        : label && !label.includes(".") && path.length === 0
          ? label
          : undefined;
    if (
      game &&
      slug.test(game) &&
      game.length <= 64 &&
      !["www", "docs", "api", "blog", "forums", "g"].includes(game)
    )
      return provider("mod_io", "mod.io", "modio", game, `https://mod.io/g/${game}`);
    return;
  }
  if (host === "steamcommunity.com") {
    const app =
      path[0] === "app" && path[2] === "workshop" && path.length === 3
        ? path[1]
        : path[0] === "workshop" && path[1] === "browse" && path.length === 2
          ? (url.searchParams.get("appid") ?? undefined)
          : undefined;
    if (app && /^[1-9]\d{0,9}$/u.test(app))
      return provider(
        "community_site",
        "Steam Workshop",
        "workshop",
        app,
        `https://steamcommunity.com/app/${app}/workshop/`,
      );
    return;
  }
  if (host === "www.quaddicted.com" || host === "quaddicted.com") {
    if (path.length === 0 || (path.length === 1 && path[0] === "reviews"))
      return provider(
        "community_site",
        "Quaddicted",
        "quaddicted",
        "quaddicted",
        "https://www.quaddicted.com/reviews/",
      );
    return;
  }
  if (providerHost.test(host)) return;

  // Project-owned collections and pages need an HTTPS link in mod context.
  if (!secure || url.search || url.hash || !context.modContext) return;
  if (host === "github.com") {
    const [owner, repo, route, page] = path;
    if (!owner || !repo || !pageSegment.test(owner) || !pageSegment.test(repo)) return;
    if (
      (path.length === 2 || (path.length === 3 && route === "releases")) &&
      /mods(?:[-_.]?index)?$|(?:^|[-_.])mods(?:[-_.]|$)/iu.test(repo) &&
      !/template|sdk|tool|kit|loader|manager|api|emulator|cheat|pnach|pchtxt|ps[1-5]|switch|wiiu|cemu|yuzu|ryujinx/iu.test(
        repo,
      )
    )
      return {
        rule: "project-collection",
        site: "community_site",
        // Repository names hold no spaces, so a shortened name never ends in one.
        name: repo.length <= 70 ? `${repo} on GitHub` : repo.slice(0, 80),
        url: `https://github.com/${owner}/${repo}`,
        key: `${owner}/${repo}`.toLowerCase(),
      };
    if (
      path.length === 4 &&
      route === "wiki" &&
      page &&
      /^(?:community-)?mods$|^mod-list$|^installing-mods$/iu.test(page) &&
      context.provider !== "gitlab" &&
      `${owner}/${repo}`.toLowerCase() === context.subject.toLowerCase()
    )
      return {
        rule: "project-wiki",
        site: "community_site",
        name: "Project wiki",
        url: `https://github.com/${owner}/${repo}/wiki/${page}`,
        key: `${owner}/${repo}/wiki`.toLowerCase(),
      };
    return;
  }
  if (host === "gitlab.com" && path.at(-3) === "-" && path.at(-2) === "wikis") {
    const page = path.at(-1);
    const project = path.slice(0, -3).join("/");
    if (
      context.provider === "gitlab" &&
      project.toLowerCase() === context.subject.toLowerCase() &&
      page &&
      /^(?:community-)?mods$|^mod-list$|^installing-mods$/iu.test(page)
    )
      return {
        rule: "project-wiki",
        site: "community_site",
        name: "Project wiki",
        url: `https://gitlab.com/${project}/-/wikis/${page}`,
        key: `gitlab:${project}/wiki`.toLowerCase(),
      };
    return;
  }
  if (linkDenylist.has(host) || !publicDnsHost(host)) return;
  const last = path.at(-1);
  if (
    last &&
    path.length <= 6 &&
    path.every((part) => pageSegment.test(part)) &&
    /^(?:mods|addons|add-ons|mod-library|mod-list|community-mods)(?:\.html?)?$/iu.test(last)
  ) {
    const href = `https://${host}/${path.join("/")}`;
    if (href.length > 256) return;
    return {
      rule: "project-mods-page",
      site: "community_site",
      name: host.replace(/^www\./u, "").slice(0, 80),
      url: href,
      key: href.toLowerCase(),
    };
  }
}

/** Accepted destinations in document order, with separately held provider groups. */
export async function assessReadmeModDestinations(
  text: string,
  subject: string,
  provider?: "gitlab",
) {
  const { default: MarkdownIt } = await import("markdown-it");
  const parser = new MarkdownIt("commonmark", { html: true, linkify: true }).enable("linkify");
  const tokens = parser.parse(text, {});
  const found: Candidate[] = [];
  let quoted = 0;
  // Headings nest: a subsection inherits its parents' exclusion and mod context.
  const headings: { level: number; text: string }[] = [];
  let section = "";
  let excluded = false;
  const hrefs = (html: string) =>
    [
      ...html
        .replace(/<!--[\s\S]*?(?:-->|$)/gu, "")
        .matchAll(/\bhref\s*=\s*"(https?:\/\/[^"\s]{1,1024})"/giu),
    ].map((match) => match[1]!);
  for (let index = 0; index < tokens.length; index++) {
    const block = tokens[index]!;
    if (block.type === "blockquote_open") quoted++;
    if (block.type === "blockquote_close") quoted--;
    if (block.type === "heading_open") {
      const level = Number(block.tag.slice(1)) || 1;
      while (headings.length && headings.at(-1)!.level >= level) headings.pop();
      headings.push({ level, text: tokens[index + 1]?.content ?? "" });
      section = headings.map(({ text }) => text).join(" / ");
      excluded = headings.some(({ text }) => excludedSection.test(text));
      continue;
    }
    if (quoted > 0 || excluded) continue;
    if (block.type === "html_block") {
      if (/^<(?:pre|code|script|style|template)\b/iu.test(block.content.trimStart())) continue;
      const context = modContext.test(section) || modContext.test(block.content);
      for (const href of hrefs(block.content)) {
        const candidate = classifyReadmeModLink(href, { modContext: context, subject, provider });
        if (candidate) found.push(candidate);
      }
      continue;
    }
    if (block.type !== "inline") continue;
    const children = block.children ?? [];
    const words = children
      .filter((token) => token.type === "text")
      .map((token) => token.content)
      .join(" ");
    const context = modContext.test(section) || modContext.test(words);
    const opaque: string[] = [];
    for (const token of children) {
      if (token.type === "html_inline") {
        const tag = /^<(\/?)(code|pre|script|style|template|blockquote)(?=[\s>])/iu.exec(
          token.content,
        );
        const name = tag?.[2]?.toLowerCase();
        if (name && !tag?.[1]) opaque.push(name);
        else if (name && opaque.at(-1) === name) opaque.pop();
        else if (!opaque.length)
          for (const href of hrefs(token.content)) {
            const candidate = classifyReadmeModLink(href, {
              modContext: context,
              subject,
              provider,
            });
            if (candidate) found.push(candidate);
          }
        continue;
      }
      if (opaque.length || token.type !== "link_open") continue;
      const href = token.attrGet("href");
      if (typeof href !== "string" || href.length > 1024) continue;
      const candidate = classifyReadmeModLink(href, { modContext: context, subject, provider });
      if (candidate) found.push(candidate);
    }
  }
  // A README that points at two different communities on one provider does
  // not establish which one belongs to this port. A direct community link
  // outranks communities inferred from individual mod pages.
  const byProvider = new Map<ProviderId, Candidate[]>();
  for (const candidate of found)
    if (candidate.provider) {
      const entries = byProvider.get(candidate.provider) ?? [];
      entries.push(candidate);
      byProvider.set(candidate.provider, entries);
    }
  const providerChoice = new Map<ProviderId, Candidate>();
  const ambiguities: ReadmeModAmbiguity[] = [];
  for (const [provider, entries] of byProvider) {
    const direct = entries.filter((entry) => entry.rule === "provider-community");
    const pool = direct.length ? direct : entries;
    const first = pool[0]!;
    const conflicting = pool.find((entry) => entry.key !== first.key);
    if (conflicting) {
      const urls: [string, string] =
        first.url < conflicting.url ? [first.url, conflicting.url] : [conflicting.url, first.url];
      ambiguities.push({ provider, urls });
    } else {
      providerChoice.set(provider, first);
    }
  }
  const result: ReadmeModDestination[] = [];
  const seen = new Set<string>();
  for (const candidate of found) {
    if (candidate.provider && providerChoice.get(candidate.provider) !== candidate) continue;
    const destination = {
      rule: candidate.rule,
      site: candidate.site,
      name: candidate.name,
      url: candidate.url,
    };
    // Never record what Core would refuse; one bad link drops only itself.
    if (seen.has(candidate.url.toLowerCase()) || !validDestination(destination)) continue;
    seen.add(candidate.url.toLowerCase());
    result.push(destination);
    if (result.length === maximumDestinations) break;
  }
  return { destinations: result, ambiguities };
}

type ScopeRead = (
  endpoint: string,
  hours?: number,
  reuseCached?: boolean,
) => Promise<{ status: string; body?: unknown; reason?: string; retry_after?: string }>;

function readmeBytes(body: Record<string, unknown>) {
  if (
    body.type !== "file" ||
    body.encoding !== "base64" ||
    typeof body.content !== "string" ||
    typeof body.sha !== "string" ||
    !/^[a-f0-9]{40}$/u.test(body.sha) ||
    !Number.isSafeInteger(body.size) ||
    Number(body.size) < 1
  )
    return null;
  const encoded = body.content.replace(/[\r\n]/gu, "");
  const bytes = Buffer.from(encoded, "base64");
  if (
    bytes.length !== body.size ||
    bytes.toString("base64") !== encoded ||
    createHash("sha1").update(`blob ${bytes.length}\0`).update(bytes).digest("hex") !== body.sha
  )
    return null;
  return bytes;
}

/** One README read for one exact public repository. */
export async function observeReadmeModSources(
  repository: { slug: string; id: number },
  read: ScopeRead,
  digests: readonly string[] = readmeStatementDigests(repository.slug),
): Promise<ReadmeModObservation> {
  if (!Number.isSafeInteger(repository.id) || repository.id <= 0)
    throw new Error("README mod observation requires a positive GitHub repository ID.");
  const file = await read(`repositories/${repository.id}/readme`, 24);
  if (file.status === "unavailable" && file.reason === "provider-not-found")
    return {
      state: "observed",
      repository_id: repository.id,
      path: "",
      blob: "",
      destinations: [],
      ambiguities: [],
      // Without a README every reviewed statement is withdrawn.
      ...(digests.length > 0 ? { statements: findModSupportStatements("", digests) } : {}),
    };
  if (file.status !== "observed")
    return {
      state: "unavailable",
      reason: file.reason ?? "project-document-unobserved",
      ...(file.retry_after ? { retry_after: file.retry_after } : {}),
    };
  const body = file.body;
  if (!isRecord(body) || typeof body.path !== "string" || typeof body.html_url !== "string")
    return { state: "unavailable", reason: "project-document-unverified" };
  // The response names the repository it came from. A different repository
  // means the bound identity moved and must be re-established first.
  const owner = /^https:\/\/github\.com\/([A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+)\/blob\//u.exec(
    body.html_url,
  )?.[1];
  if (!owner || owner.toLowerCase() !== repository.slug.toLowerCase())
    return { state: "held", reason: "repository-binding-unresolved" };
  return readmeModDocument(repository, { ...body, path: body.path }, digests);
}

/** Apply the same path, bytes and destination rules to a provider's bound document. */
export async function readmeModDocument(
  repository: { id: number; slug: string; provider?: "gitlab" },
  body: Record<string, unknown> & { path: string },
  digests: readonly string[] = readmeStatementDigests(repository.slug, repository.provider),
): Promise<ReadmeModObservation> {
  if (
    body.path.length > 256 ||
    !/^(?:[A-Za-z0-9_-][A-Za-z0-9_.-]*\/)*[A-Za-z0-9_-][A-Za-z0-9_.-]*$/u.test(body.path)
  )
    return { state: "held", reason: "project-document-path-unsupported" };
  // Deterministic refusals are holds: they withdraw an earlier proof instead
  // of retrying and republishing it indefinitely.
  if (Number(body.size) > maximumReadmeBytes)
    return { state: "held", reason: "project-document-too-large" };
  const bytes = readmeBytes(body);
  if (!bytes) return { state: "unavailable", reason: "project-document-unverified" };
  let text: string;
  try {
    text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    return { state: "held", reason: "project-document-not-text" };
  }
  return {
    state: "observed",
    repository_id: repository.id,
    path: body.path,
    blob: String(body.sha),
    ...(await assessReadmeModDestinations(text, repository.slug, repository.provider)),
    ...(digests.length > 0 ? { statements: findModSupportStatements(text, digests) } : {}),
  };
}

function readmeProjectSlug(listing: unknown) {
  if (
    !isRecord(listing) ||
    typeof listing.project_url !== "string" ||
    usesScummvmEngine({ listing })
  )
    return undefined;
  try {
    const slug = githubRepository(listing.project_url);
    return slug &&
      /^[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}\/[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}$/u.test(slug)
      ? slug
      : undefined;
  } catch {
    return undefined;
  }
}

export function readmeProjects(listings: readonly unknown[], sources: readonly ObservableSource[]) {
  const projects = new Map<string, { slug: string; port_ids: string[]; releaseScope: boolean }>();
  for (const listing of listings) {
    if (!isRecord(listing) || typeof listing.id !== "string") continue;
    const slug = readmeProjectSlug(listing);
    if (!slug) continue;
    const key = slug.toLowerCase();
    const project = projects.get(key) ?? { slug, port_ids: [], releaseScope: false };
    project.port_ids.push(listing.id);
    projects.set(key, project);
  }
  for (const source of sources) {
    if ((source.provider ?? "github") !== "github") continue;
    const slug = source.repository.toLowerCase();
    const project = projects.get(slug);
    if (
      project &&
      source.ports.some((port) => readmeProjectSlug(port.listing)?.toLowerCase() === slug)
    )
      project.releaseScope = true;
  }
  for (const project of projects.values()) project.port_ids.sort();
  return projects;
}

/** Group all exact project consumers together even if some use other download channels. */
export function readmeModSubjects(
  sources: readonly ObservableSource[],
  identities: Readonly<Record<string, { repository_id: number | null }>>,
  projects = readmeProjects(
    sources.flatMap((source) => source.ports.flatMap(({ listing }) => (listing ? [listing] : []))),
    sources,
  ),
): ReadmeModSubject[] {
  const byId = new Map<number, { slug: string; ports: Set<string> }>();
  const bySlug = new Map<string, number>();
  const conflicted = new Set<number>();
  for (const source of sources) {
    if ((source.provider ?? "github") !== "github") continue;
    const id = identities[source.key]?.repository_id;
    if (!id) continue;
    const slug = source.repository.toLowerCase();
    const project = projects.get(slug);
    if (!project?.releaseScope) continue;
    const entry = byId.get(id);
    if (entry && entry.slug.toLowerCase() !== slug) conflicted.add(id);
    const existingId = bySlug.get(slug);
    if (existingId !== undefined && existingId !== id) {
      conflicted.add(existingId);
      conflicted.add(id);
    }
    bySlug.set(slug, id);
    byId.set(id, { slug: source.repository, ports: new Set(project.port_ids) });
  }
  return [...byId]
    .filter(([id]) => !conflicted.has(id))
    .map(([repository_id, { slug: repositorySlug, ports }]) => {
      const port_ids = [...ports].sort();
      return {
        repository_id,
        slug: repositorySlug,
        port_ids,
        binding: observationHash([
          readmeModSourcePolicy,
          repository_id,
          repositorySlug.toLowerCase(),
          port_ids,
        ]),
      };
    })
    .sort((a, b) => a.repository_id - b.repository_id);
}

/** Spread renewals so the backfill does not return as one weekly burst. */
export function readmeModCadenceHours(repositoryId: number) {
  return 6 * 24 + (repositoryId % 48);
}

const sha = /^[a-f0-9]{64}$/u;
const blob = /^[a-f0-9]{40}$/u;

function validDestination(value: unknown): value is ReadmeModDestination {
  if (
    !isRecord(value) ||
    Object.keys(value).length !== 4 ||
    !readmeModRules.includes(value.rule as ReadmeModRule) ||
    !["nexus_mods", "mod_io", "mod_db", "community_site"].includes(value.site as string) ||
    typeof value.name !== "string" ||
    !value.name ||
    value.name.length > 80 ||
    value.name.trim() !== value.name ||
    /[<>\p{Cc}\\]/u.test(value.name) ||
    typeof value.url !== "string" ||
    value.url.length > 256
  )
    return false;
  const url = URL.parse(value.url);
  return Boolean(
    url &&
    url.protocol === "https:" &&
    url.href === value.url &&
    !url.search &&
    !url.hash &&
    !url.port &&
    !url.username &&
    !url.password &&
    !value.url.includes("%") &&
    !value.url.includes("\\") &&
    publicDnsHost(url.hostname) &&
    url.pathname.split("/").every((segment) => segment !== "." && segment !== ".."),
  );
}

function validAmbiguities(
  value: unknown,
  destinations: ReadmeModDestination[],
): value is ReadmeModAmbiguity[] {
  if (!Array.isArray(value) || value.length > providerIds.length) return false;
  const context = { modContext: true, subject: "" };
  const providers = new Set(
    destinations.map(({ url }) => classifyReadmeModLink(url, context)?.provider),
  );
  for (const entry of value) {
    if (!isRecord(entry) || Object.keys(entry).length !== 2) return false;
    const provider = providerIds.find((id) => id === entry.provider);
    if (
      !provider ||
      providers.has(provider) ||
      !Array.isArray(entry.urls) ||
      entry.urls.length !== 2 ||
      !entry.urls.every((url: unknown) => typeof url === "string" && url.length <= 256)
    )
      return false;
    const [left, right] = entry.urls as [string, string];
    const first = classifyReadmeModLink(left, context);
    const second = classifyReadmeModLink(right, context);
    if (
      !first ||
      !second ||
      first.url !== left ||
      second.url !== right ||
      first.provider !== provider ||
      second.provider !== provider ||
      first.key === second.key ||
      left >= right
    )
      return false;
    providers.add(provider);
  }
  return true;
}

/** The DNS names Core accepts for a declared address (`mod_source::checked_url`). */
export function publicDnsHost(host: string) {
  const labels = host.split(".");
  return (
    labels.length > 1 &&
    labels.every((label) => /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/u.test(label)) &&
    // An all-digit final label is an IP literal, which has no domain.
    !/^\d+$/u.test(labels.at(-1)!) &&
    !/\.(?:localhost|local|internal)$/u.test(host)
  );
}

export function validateReadmeModProgress(
  value: unknown,
  now: number,
): asserts value is Record<string, ReadmeModProgress> {
  if (!isRecord(value) || Object.keys(value).length > 16384)
    throw new Error("Invalid README mod checkpoint");
  for (const [id, entry] of Object.entries(value)) {
    if (
      !/^[1-9]\d{0,15}$/u.test(id) ||
      !isRecord(entry) ||
      Object.keys(entry).length !== 6 ||
      typeof entry.binding !== "string" ||
      !sha.test(entry.binding) ||
      typeof entry.last_attempt_at !== "string" ||
      typeof entry.next_due_at !== "string" ||
      !Number.isFinite(Date.parse(entry.last_attempt_at)) ||
      Date.parse(entry.last_attempt_at) > now ||
      !(Date.parse(entry.next_due_at) > Date.parse(entry.last_attempt_at)) ||
      !["observed", "held", "unavailable"].includes(entry.outcome as string) ||
      (entry.outcome === "observed"
        ? entry.reason !== null || !entry.last_success
        : typeof entry.reason !== "string" || !/^[a-z0-9-]{1,96}$/u.test(entry.reason)) ||
      (entry.outcome === "held" && entry.last_success !== null)
    )
      throw new Error("Invalid README mod checkpoint entry");
    if (entry.last_success === null) continue;
    const success = entry.last_success;
    const proof = isRecord(success) ? success.proof : undefined;
    if (
      !isRecord(success) ||
      Object.keys(success).length !== 2 ||
      typeof success.observed_at !== "string" ||
      !Number.isFinite(Date.parse(success.observed_at)) ||
      Date.parse(success.observed_at) > Date.parse(entry.last_attempt_at) ||
      (entry.outcome === "observed" && success.observed_at !== entry.last_attempt_at) ||
      !isRecord(proof) ||
      Object.keys(proof).length !==
        5 + (proof.ambiguities === undefined ? 0 : 1) + (proof.statements === undefined ? 0 : 1) ||
      (proof.statements !== undefined && !validStatements(proof.statements, proof.blob === "")) ||
      proof.state !== "observed" ||
      proof.repository_id !== Number(id) ||
      typeof proof.path !== "string" ||
      proof.path.length > 256 ||
      typeof proof.blob !== "string" ||
      (proof.blob !== "" && !blob.test(proof.blob)) ||
      (proof.blob === "") !== (proof.path === "") ||
      !Array.isArray(proof.destinations) ||
      proof.destinations.length > maximumDestinations ||
      (proof.blob === "" && proof.destinations.length > 0) ||
      !proof.destinations.every(validDestination) ||
      (proof.ambiguities !== undefined &&
        (!validAmbiguities(proof.ambiguities, proof.destinations) ||
          (proof.blob === "" && proof.ambiguities.length > 0)))
    )
      throw new Error("Invalid README mod proof");
  }
}

function validStatements(value: unknown, withoutDocument: boolean) {
  if (!Array.isArray(value) || value.length < 1 || value.length > maximumRepositoryStatements)
    return false;
  let previous = "";
  for (const statement of value as unknown[]) {
    if (
      !isRecord(statement) ||
      Object.keys(statement).length !== 2 ||
      typeof statement.sha256 !== "string" ||
      !sha.test(statement.sha256) ||
      statement.sha256 <= previous ||
      !(
        statement.line === null ||
        (!withoutDocument && Number.isSafeInteger(statement.line) && Number(statement.line) >= 1)
      )
    )
      return false;
    previous = statement.sha256;
  }
  return true;
}

export function recordReadmeModAttempt(
  subject: ReadmeModSubject,
  result: ReadmeModObservation,
  previous: ReadmeModProgress | undefined,
  now: number,
  retryHours: number,
): ReadmeModProgress {
  if (result.state === "observed" && result.repository_id !== subject.repository_id)
    throw new Error("README mod proof does not match its subject");
  const at = new Date(now).toISOString();
  const retry = result.state === "unavailable" ? Date.parse(result.retry_after ?? "") : NaN;
  const hours =
    result.state === "unavailable" ? retryHours : readmeModCadenceHours(subject.repository_id);
  const next = now + hours * 3_600_000;
  return {
    binding: subject.binding,
    last_attempt_at: at,
    outcome: result.state,
    reason: result.state === "observed" ? null : result.reason,
    next_due_at: new Date(Number.isFinite(retry) ? Math.max(next, retry) : next).toISOString(),
    last_success:
      result.state === "observed"
        ? { observed_at: at, proof: result }
        : result.state === "unavailable" && previous?.binding === subject.binding
          ? previous.last_success
          : null,
  };
}

const thunderstoreCommunity = /^https:\/\/thunderstore\.io\/c\/[a-z0-9]+(?:[-_][a-z0-9]+)*\/$/u;

/** Stable per destination, so a change of discovery rule keeps a player's hide.
 * Thunderstore communities use the repository-bound generated ID that released
 * readers already scope hides and duplicates to by community. */
export function readmeModPortalId(url: string, repositoryId: number, provider?: "gitlab") {
  if (provider !== "gitlab" && thunderstoreCommunity.test(url))
    return `obs-gh-thunderstore-${repositoryId}`;
  return readmeModPortalPrefix + createHash("sha256").update(url).digest("hex").slice(0, 20);
}

/** Listing portals for one listing from its repository's accepted README proof. */
export const readmeModRetentionDays = 21;

export function readmeModPortals(
  subject: ReadmeModSubject,
  entry: ReadmeModProgress | undefined,
  now: number,
) {
  if (!entry || entry.binding !== subject.binding || entry.outcome === "held") return [];
  const success = entry.last_success;
  const proof = success?.proof;
  if (!success || !proof || proof.repository_id !== subject.repository_id) return [];
  // Unavailable reads keep a proof for a bounded time only.
  if (
    entry.outcome === "unavailable" &&
    now - Date.parse(success.observed_at) > readmeModRetentionDays * 86_400_000
  )
    return [];
  const instructions =
    subject.port_ids.length > 1 ? readmeModInstructions.engine : readmeModInstructions.port;
  // A community inferred from one mod page is game-specific; an engine shared
  // by several games does not establish it for each of them.
  const destinations =
    subject.port_ids.length > 1
      ? proof.destinations.filter(({ rule }) => rule !== "provider-item-community")
      : proof.destinations;
  return destinations.map((destination) => ({
    id: readmeModPortalId(destination.url, subject.repository_id, subject.provider),
    site: destination.site,
    name: destination.name,
    url: destination.url,
    instructions,
  }));
}

/** Previously signed README portals, retained only while the checkpoint is unreadable. */
export function isReadmeModPortal(portal: unknown): portal is {
  id: string;
  site: Site;
  name: string;
  url: string;
  instructions: string;
} {
  return (
    isRecord(portal) &&
    Object.keys(portal).length === 5 &&
    typeof portal.id === "string" &&
    typeof portal.url === "string" &&
    (portal.id === readmeModPortalId(portal.url, 0, "gitlab") ||
      (thunderstoreCommunity.test(portal.url) &&
        /^obs-gh-thunderstore-[1-9]\d*$/u.test(portal.id))) &&
    Object.values(readmeModInstructions).includes(portal.instructions as never) &&
    validDestination({
      rule: "provider-community",
      site: portal.site,
      name: portal.name,
      url: portal.url,
    })
  );
}

/** Listing format that carries `upstream_mod_support`. */
export const upstreamModSupportListingFormat = 23;
/** A statement the README lane has not confirmed for this long is withdrawn. */
export const upstreamModSupportFreshDays = 28;

export interface UpstreamModSupport {
  provider: "github";
  repository_id: number;
  repository: string;
  readme_path: string;
  readme_blob_sha: string;
  line: number;
  statement_sha256: string;
  observed_at: string;
  fresh_until: string;
}

/**
 * Each listing's upstream mod support statement from the README proof that
 * speaks for it (see listingReadmeProofs), or undefined when no current proof
 * confirms it. A proof counts only when it checked exactly the statements the
 * registry reviews now for that repository, so a registry edit waits for the
 * next README read.
 */
export function upstreamModSupportDefaults(
  proofs:
    | ((listingId: string) =>
        | { state: "held" }
        | {
            state: "proof";
            subject: ReadmeModSubject | null;
            progress: ReadmeModProgress | undefined;
          }
        | undefined)
    | undefined,
  registry: ModSupportStatementRegistry | undefined,
  now: number,
) {
  if (!proofs || !registry) return undefined;
  const statements = new Map(registry.statements.map((entry) => [entry.listing, entry]));
  const reviewed = statementDigestsByRepository(registry);
  return (listing: Record<string, unknown>): UpstreamModSupport | undefined => {
    const statement = typeof listing.id === "string" ? statements.get(listing.id) : undefined;
    const project = readmeProjectSlug(listing)?.toLowerCase();
    if (!statement || project !== statement.repository.toLowerCase()) return undefined;
    const chosen = proofs(String(listing.id));
    if (chosen?.state !== "proof" || !chosen.subject) return undefined;
    const success = chosen.progress?.last_success;
    const proof = success?.proof;
    // Core's path rule, applied per listing: one odd proof drops only its own fact.
    if (
      !success ||
      !proof?.statements ||
      proof.repository_id !== chosen.subject.repository_id ||
      proof.blob === "" ||
      proof.path.length > 256 ||
      !/^(?:[A-Za-z0-9_-][A-Za-z0-9_.-]*\/)*[A-Za-z0-9_-][A-Za-z0-9_.-]*$/u.test(proof.path)
    )
      return undefined;
    const checked = proof.statements.map(({ sha256 }) => sha256).join();
    if (checked !== (reviewed.get(project) ?? []).join()) return undefined;
    const line = proof.statements.find(({ sha256 }) => sha256 === statement.statement_sha256)?.line;
    const observed = Date.parse(success.observed_at);
    const fresh = observed + upstreamModSupportFreshDays * 86_400_000;
    if (!line || !(fresh > now)) return undefined;
    return {
      provider: "github",
      repository_id: chosen.subject.repository_id,
      repository: chosen.subject.slug,
      readme_path: proof.path,
      readme_blob_sha: proof.blob,
      line,
      statement_sha256: statement.statement_sha256,
      observed_at: new Date(observed).toISOString(),
      fresh_until: new Date(fresh).toISOString(),
    };
  };
}

/**
 * Without a readable checkpoint, a previously signed statement stays only for
 * the same project, only while the reviewed registry still accepts it, and
 * only until its own freshness ends.
 */
export function retainedUpstreamModSupport(
  listing: Record<string, unknown>,
  previous: Record<string, unknown> | undefined,
  now: number,
  registry: ModSupportStatementRegistry | undefined,
) {
  const prior = previous?.upstream_mod_support;
  // The currently reviewed registry must still accept this exact statement
  // for this project; a removed or replaced statement is not republished.
  const reviewed = registry?.statements.find(({ listing: id }) => id === listing.id);
  if (
    !reviewed ||
    !isRecord(prior) ||
    prior.statement_sha256 !== reviewed.statement_sha256 ||
    reviewed.repository.toLowerCase() !== readmeProjectSlug(listing)?.toLowerCase() ||
    typeof prior.fresh_until !== "string" ||
    !(Date.parse(prior.fresh_until) > now) ||
    readmeProjectSlug(previous)?.toLowerCase() !== readmeProjectSlug(listing)?.toLowerCase()
  )
    return undefined;
  return structuredClone(prior);
}
