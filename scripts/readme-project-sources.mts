import {
  recordReadmeModAttempt,
  readmeModSourcePolicy,
  validateReadmeModProgress,
  type ReadmeModObservation,
  type ReadmeModProgress,
  type ReadmeModSubject,
} from "./readme-mod-sources.mts";
import { isRecord } from "./runtime-values.mts";
import { observationHash } from "./upstream-observer.mts";

export const maxReadmeProjectRows = 16384;

const repositorySlug = /^[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}\/[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}$/u;
export const gitlabRepositorySlug =
  /^(?=.{3,256}$)(?:[A-Za-z0-9_][A-Za-z0-9_.-]{0,99}\/)+[A-Za-z0-9_][A-Za-z0-9_.-]{0,99}$/u;

export interface ReadmeProject {
  slug: string;
  port_ids: string[];
  provider?: "gitlab";
}

export interface ReadmeProjectProgress {
  repository_id: number | null;
  progress: ReadmeModProgress | null;
  next_due_at: string;
  reason: string | null;
}

/** Retain exact project IDs already established by release observation. */
export function readmeRepositoryPins(sources: unknown, provider: "github" | "gitlab" = "github") {
  const pins = new Map<string, number | null>();
  if (!isRecord(sources)) return pins;
  for (const entry of Object.values(sources)) {
    if (
      !isRecord(entry) ||
      (entry.provider ?? "github") !== provider ||
      typeof entry.repository !== "string" ||
      !(provider === "github" ? repositorySlug : gitlabRepositorySlug).test(entry.repository) ||
      typeof entry.repository_id !== "number" ||
      !Number.isSafeInteger(entry.repository_id) ||
      entry.repository_id <= 0
    )
      continue;
    const slug = entry.repository.toLowerCase();
    const prior = pins.get(slug);
    pins.set(
      slug,
      prior === undefined || prior === entry.repository_id ? entry.repository_id : null,
    );
  }
  return pins;
}

export function readmeProjectPinConflicts(
  releaseId: number | null | undefined,
  projectId: number | null | undefined,
) {
  return (
    releaseId === null || (releaseId !== undefined && projectId != null && releaseId !== projectId)
  );
}

export function readmeProjectSubject(
  project: ReadmeProject,
  repository_id: number,
): ReadmeModSubject {
  return {
    ...project,
    repository_id,
    binding: observationHash([
      readmeModSourcePolicy,
      ...(project.provider ? [project.provider] : []),
      repository_id,
      project.slug.toLowerCase(),
      project.port_ids,
    ]),
  };
}

export function newestBoundReadmeProgress(
  subject: ReadmeModSubject,
  first: ReadmeModProgress | null | undefined,
  second: ReadmeModProgress | null | undefined,
) {
  const matchingFirst = first?.binding === subject.binding ? first : undefined;
  const matchingSecond = second?.binding === subject.binding ? second : undefined;
  if (matchingFirst && matchingSecond) {
    if (matchingFirst.last_attempt_at === matchingSecond.last_attempt_at)
      return matchingSecond.outcome === "held" ? matchingSecond : matchingFirst;
    return matchingFirst.last_attempt_at > matchingSecond.last_attempt_at
      ? matchingFirst
      : matchingSecond;
  }
  return matchingFirst ?? matchingSecond;
}

export function readmeProjectIdentity(body: unknown, slug: string) {
  return isRecord(body) &&
    typeof body.id === "number" &&
    Number.isSafeInteger(body.id) &&
    body.id > 0 &&
    body.private === false &&
    typeof body.full_name === "string" &&
    body.full_name.toLowerCase() === slug.toLowerCase()
    ? body.id
    : undefined;
}

export function recordReadmeProjectAttempt(
  project: ReadmeProject,
  prior: ReadmeProjectProgress | undefined,
  id: number | undefined,
  result: ReadmeModObservation,
  now: number,
  retryHours: number,
): ReadmeProjectProgress {
  const boundId = prior?.repository_id ?? id ?? null;
  if (boundId === null) {
    const retryAt = result.state === "unavailable" ? Date.parse(result.retry_after ?? "") : NaN;
    const next = now + retryHours * 3_600_000;
    return {
      repository_id: null,
      progress: null,
      next_due_at: new Date(
        Number.isFinite(retryAt) ? Math.max(next, retryAt) : next,
      ).toISOString(),
      reason: result.state === "observed" ? "repository-binding-unresolved" : result.reason,
    };
  }
  const subject = readmeProjectSubject(project, boundId);
  const progress = recordReadmeModAttempt(
    subject,
    id !== undefined && id !== boundId
      ? { state: "held", reason: "project-repository-id-changed" }
      : result,
    prior?.progress?.binding === subject.binding ? prior.progress : undefined,
    now,
    retryHours,
  );
  return {
    repository_id: boundId,
    progress,
    next_due_at: progress.next_due_at,
    reason: progress.reason,
  };
}

export function validateReadmeProjectProgress(
  value: unknown,
  now: number,
  provider: "github" | "gitlab" = "github",
): asserts value is Record<string, ReadmeProjectProgress> {
  if (!isRecord(value) || Object.keys(value).length > maxReadmeProjectRows)
    throw Error("Invalid separate README project checkpoint");
  for (const [slug, row] of Object.entries(value)) {
    if (
      !(provider === "github" ? repositorySlug : gitlabRepositorySlug).test(slug) ||
      slug !== slug.toLowerCase() ||
      !isRecord(row) ||
      Object.keys(row).length !== 4 ||
      typeof row.next_due_at !== "string" ||
      !Number.isFinite(Date.parse(row.next_due_at)) ||
      !(
        row.reason === null ||
        (typeof row.reason === "string" && /^[a-z0-9-]{1,96}$/u.test(row.reason))
      )
    )
      throw Error("Invalid separate README project entry");
    if (row.repository_id === null) {
      if (row.progress !== null || row.reason === null)
        throw Error("An unverified project cannot retain README authority");
      continue;
    }
    if (
      typeof row.repository_id !== "number" ||
      !Number.isSafeInteger(row.repository_id) ||
      row.repository_id <= 0
    )
      throw Error("Invalid separate README project repository ID");
    if (row.progress === null && row.reason === "project-readme-deferred") continue;
    const entry = { [row.repository_id]: row.progress };
    validateReadmeModProgress(entry, now);
    if (
      entry[row.repository_id]?.next_due_at !== row.next_due_at ||
      entry[row.repository_id]?.reason !== row.reason
    )
      throw Error("Invalid separate README project evidence clock");
  }
}
