/**
 * Delivers one changes-only maintenance digest as an issue comment (#4129,
 * automation audit A48) and prints the comment URL that `acknowledge` records
 * as the delivery receipt. The comment ends with the digest file's SHA-256
 * marker. A retry with the same digest finds that marker on an existing
 * workflow-bot comment and reuses it instead of posting again.
 */
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createGitHubClient, iterateGitHubPages } from "./github-client.mts";

/** GitHub accepts 65,536 characters; keep room for the header and marker. */
export const digestCommentLimit = 60_000;
const botLogin = "github-actions[bot]";

export function digestMarker(digestBytes: Buffer | string) {
  return `<!-- portcove-maintenance-digest sha256:${createHash("sha256").update(digestBytes).digest("hex")} -->`;
}

/** The comment body: a count header, the run link, the bounded digest and the marker. */
export function digestComment(options: {
  entries: number;
  markdown: string;
  marker: string;
  runUrl: string;
}) {
  let text = options.markdown;
  if (text.length > digestCommentLimit) {
    text = text.slice(0, text.lastIndexOf("\n", digestCommentLimit) + 1);
    text += "\n_Truncated. The complete digest is in the run's maintenance report artifact._\n";
  }
  return `### Maintenance changes: ${options.entries}\n\nScheduled run: ${options.runUrl}\n\n${text}\n${options.marker}\n`;
}

/** The URL of an existing workflow-bot comment that carries this digest's marker. */
export function markedComment(comments: readonly unknown[], marker: string) {
  for (const comment of comments) {
    if (typeof comment !== "object" || comment === null) continue;
    const { user, body, html_url: url } = comment as Record<string, unknown>;
    const login =
      typeof user === "object" && user !== null ? (user as Record<string, unknown>).login : null;
    if (
      login === botLogin &&
      typeof body === "string" &&
      body.includes(marker) &&
      typeof url === "string"
    )
      return url;
  }
  return null;
}

/** Only this issue's comment list and a new comment on it are reachable. */
export function allowDigestRequest(repository: string, issue: number) {
  const comments = `/repos/${repository}/issues/${issue}/comments`;
  // GitHub Link headers name later list pages by the numeric repository path.
  const numeric = new RegExp(`^/repositories/[1-9]\\d*/issues/${issue}/comments$`, "u");
  return (method: string, url: URL) =>
    url.pathname === comments
      ? method === "GET" || method === "POST"
      : method === "GET" && numeric.test(url.pathname);
}

export function receiptUrl(value: unknown, repository: string, issue: number) {
  const pattern = new RegExp(
    `^https://github\\.com/${repository.replace(/[.]/gu, "\\.")}/issues/${issue}#issuecomment-[1-9]\\d*$`,
    "u",
  );
  if (typeof value !== "string" || !pattern.test(value))
    throw new Error("GitHub did not return a comment URL on the digest issue");
  return value;
}

async function deliver(directory: string, repository: string, issue: number, runUrl: string) {
  const digestBytes = readFileSync(path.join(directory, "digest.json"));
  const digest = JSON.parse(digestBytes.toString("utf8")) as Record<string, unknown>;
  if (
    digest.format !== "portcove-maintenance-digest" ||
    digest.format_version !== 1 ||
    !Array.isArray(digest.entries) ||
    !digest.entries.length
  )
    throw new Error("Only a non-empty format-1 maintenance digest is delivered");
  const marker = digestMarker(digestBytes);
  const token = process.env.GH_TOKEN || process.env.GITHUB_TOKEN;
  if (!token) throw new Error("Digest delivery requires the workflow token");
  const sdk = await createGitHubClient({
    credential: { kind: "explicit", token },
    deadline: performance.now() + 4 * 60_000,
    headers: { accept: "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28" },
    allowRequest: allowDigestRequest(repository, issue),
  });
  const endpoint = `/repos/${repository}/issues/${issue}/comments`;
  const comments: unknown[] = [];
  for await (const page of iterateGitHubPages(sdk, { url: `${endpoint}?per_page=100` })) {
    if (!Array.isArray(page.data)) throw new Error("The digest issue's comment list is incomplete");
    comments.push(...(page.data as unknown[]));
  }
  const existing = markedComment(comments, marker);
  if (existing) return { receipt: receiptUrl(existing, repository, issue), reused: true };
  const created = await sdk.request({
    method: "POST",
    url: endpoint,
    data: {
      body: digestComment({
        entries: digest.entries.length,
        markdown: readFileSync(path.join(directory, "digest.md"), "utf8"),
        marker,
        runUrl,
      }),
    },
    request: { portcove: { replay: "once", attempts: 0 } },
  });
  const url = (created.data as Record<string, unknown> | null)?.html_url;
  return { receipt: receiptUrl(url, repository, issue), reused: false };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [directory, repository, issue, runUrl] = process.argv.slice(2);
  if (
    !directory ||
    !repository ||
    !/^[A-Za-z0-9-]+\/[A-Za-z0-9._-]+$/u.test(repository) ||
    !issue ||
    !/^[1-9]\d*$/u.test(issue) ||
    !runUrl
  ) {
    console.error(
      "Usage: maintenance-digest-delivery.mts DIGEST_DIR OWNER/REPOSITORY ISSUE RUN_URL",
    );
    process.exitCode = 2;
  } else {
    try {
      console.log(JSON.stringify(await deliver(directory, repository, Number(issue), runUrl)));
    } catch (error) {
      console.error(error instanceof Error ? error.message : String(error));
      process.exitCode = 1;
    }
  }
}
