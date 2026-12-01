// Reviewed statements that an upstream project supports mods.
//
// Many ports say in their README that they load mods but name no site where
// players find them. Each entry pins one such README line by its normalized
// digest. The README lane looks for that digest whenever it reads the
// project's README, so the statement is withdrawn as soon as upstream drops
// it. The statement never names a destination and grants no mod action; a
// listing that gains a mod website no longer needs it.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { isRecord } from "./runtime-values.mts";

export const modSupportStatementRegistryName = "mod-support-statements.json";
const maximumStatements = 4096;
/** Distinct statements one README may carry; the README lane records each. */
export const maximumRepositoryStatements = 16;
const listingId = /^[a-z0-9]+(?:-[a-z0-9]+)*$/u;
const repository = /^[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}\/[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}$/u;
const documentPath = /^(?:[A-Za-z0-9_-][A-Za-z0-9_.-]*\/)*[A-Za-z0-9_-][A-Za-z0-9_.-]*$/u;

export interface ModSupportStatement {
  /** The listing whose project states the support. */
  listing: string;
  /** The listing's GitHub project, `owner/name`, as reviewed. */
  repository: string;
  /** Where the reviewed statement was read. */
  readme_path: string;
  readme_blob_sha: string;
  line: number;
  /** SHA-256 of the normalized statement line; see modSupportStatementDigest. */
  statement_sha256: string;
}

export interface ModSupportStatementRegistry {
  format_version: 1;
  /** How the statements were found and reviewed. */
  method: string;
  statements: ModSupportStatement[];
}

/** Line text compared across README revisions: Unicode-normalized, spacing collapsed. */
export function normalizedStatementLine(line: string) {
  return line.normalize("NFKC").replace(/\s+/gu, " ").trim();
}

export function modSupportStatementDigest(line: string) {
  return createHash("sha256").update(normalizedStatementLine(line), "utf8").digest("hex");
}

/**
 * The 1-based line of each wanted digest in a README, or null when no line
 * matches. A statement may move within the file; only its text identifies it.
 */
export function findModSupportStatements(text: string, digests: readonly string[]) {
  const wanted = new Set(digests);
  const found = new Map<string, number>();
  if (wanted.size > 0)
    for (const [index, line] of text.split(/\r?\n/u).entries()) {
      if (normalizedStatementLine(line) === "") continue;
      const digest = modSupportStatementDigest(line);
      if (wanted.has(digest) && !found.has(digest)) found.set(digest, index + 1);
    }
  return [...wanted].sort().map((sha256) => ({ sha256, line: found.get(sha256) ?? null }));
}

export function checkModSupportStatementRegistry(value: unknown): ModSupportStatementRegistry {
  if (
    !isRecord(value) ||
    value.format_version !== 1 ||
    Object.keys(value).length !== 3 ||
    typeof value.method !== "string" ||
    value.method.trim() === "" ||
    value.method.length > 2000 ||
    !Array.isArray(value.statements) ||
    value.statements.length > maximumStatements
  )
    throw new Error("Invalid mod support statement registry.");
  const listings = new Set<string>();
  let previous = "";
  for (const entry of value.statements as unknown[]) {
    if (
      !isRecord(entry) ||
      Object.keys(entry).length !== 6 ||
      typeof entry.listing !== "string" ||
      !listingId.test(entry.listing) ||
      listings.has(entry.listing) ||
      // Sorted, so reviews show one stable diff.
      entry.listing <= previous ||
      typeof entry.repository !== "string" ||
      !repository.test(entry.repository) ||
      typeof entry.readme_path !== "string" ||
      entry.readme_path.length > 256 ||
      !documentPath.test(entry.readme_path) ||
      typeof entry.readme_blob_sha !== "string" ||
      !/^[a-f0-9]{40}$/u.test(entry.readme_blob_sha) ||
      !Number.isSafeInteger(entry.line) ||
      Number(entry.line) < 1 ||
      typeof entry.statement_sha256 !== "string" ||
      !/^[a-f0-9]{64}$/u.test(entry.statement_sha256)
    )
      throw new Error("Invalid mod support statement.");
    listings.add(entry.listing);
    previous = entry.listing;
  }
  for (const digests of statementDigestsByRepository(
    value as unknown as ModSupportStatementRegistry,
  ).values())
    if (digests.length > maximumRepositoryStatements)
      throw new Error("Too many mod support statements for one repository.");
  return value as unknown as ModSupportStatementRegistry;
}

let committed: ModSupportStatementRegistry | null | undefined;
/**
 * The reviewed registry committed beside the catalog source. A tree without
 * the file (an isolated fixture) has no statements.
 */
export function committedModSupportStatements() {
  if (committed === undefined) {
    let text: string | undefined;
    try {
      text = readFileSync(
        new URL(
          `../crates/portcove-core/catalog/${modSupportStatementRegistryName}`,
          import.meta.url,
        ),
        "utf8",
      );
    } catch (error) {
      if (!(isRecord(error) && error.code === "ENOENT")) throw error;
    }
    committed = text === undefined ? null : checkModSupportStatementRegistry(JSON.parse(text));
  }
  return committed ?? undefined;
}

/** Digests the README of one repository must still contain, by lowercase `owner/name`. */
export function statementDigestsByRepository(registry: ModSupportStatementRegistry | undefined) {
  const byRepository = new Map<string, string[]>();
  for (const statement of registry?.statements ?? []) {
    const key = statement.repository.toLowerCase();
    const digests = byRepository.get(key) ?? [];
    if (!digests.includes(statement.statement_sha256)) digests.push(statement.statement_sha256);
    byRepository.set(key, digests);
  }
  for (const digests of byRepository.values()) digests.sort();
  return byRepository;
}
