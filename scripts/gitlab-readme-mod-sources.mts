import { usesScummvmEngine } from "./catalog-route-holds.mts";
import { boundedDiscoveryRequest } from "./discovery-http.mts";
import { readmeModDocument, type ReadmeModObservation } from "./readme-mod-sources.mts";
import { gitlabRepositorySlug, type ReadmeProject } from "./readme-project-sources.mts";
import { isRecord } from "./runtime-values.mts";
import { boundedProviderRetryTime, ObservationFailure } from "./upstream-observer.mts";

const gitlabOrigin = "https://gitlab.com";

function projectSlug(url: unknown) {
  const parsed = typeof url === "string" ? URL.parse(url) : null;
  if (
    parsed?.origin !== gitlabOrigin ||
    parsed.username ||
    parsed.password ||
    parsed.search ||
    parsed.hash
  )
    return undefined;
  const slug = parsed.pathname.slice(1).replace(/\/$/u, "");
  return gitlabRepositorySlug.test(slug) && parsed.href === gitlabOrigin + parsed.pathname
    ? slug
    : undefined;
}

export function gitlabReadmeProjects(listings: readonly unknown[]) {
  const projects = new Map<string, ReadmeProject>();
  for (const listing of listings) {
    if (!isRecord(listing) || typeof listing.id !== "string" || usesScummvmEngine({ listing }))
      continue;
    const slug = projectSlug(listing.project_url);
    if (!slug) continue;
    const key = slug.toLowerCase();
    const project = projects.get(key) ?? { provider: "gitlab", slug, port_ids: [] };
    project.port_ids.push(listing.id);
    projects.set(key, project);
  }
  for (const project of projects.values()) project.port_ids.sort();
  return projects;
}

interface Account {
  admitRequest: () => void;
  observeResponse: (response: Response) => void;
  consumeResponseBytes: (bytes: number | null) => void;
}

interface GitLabReadmeResult {
  id?: number;
  deferred?: true;
  result: ReadmeModObservation;
}

/** Establish the public project by name, then read only its designated default-branch file by ID. */
export async function observeGitlabReadmeProject(
  project: ReadmeProject,
  pinnedId: number | undefined,
  account: Account,
  options: {
    fetch?: typeof fetch;
    deadline?: number;
    now?: () => number;
    signal?: AbortSignal;
  } = {},
): Promise<GitLabReadmeResult> {
  if (!gitlabRepositorySlug.test(project.slug)) throw new Error("Invalid GitLab project scope");
  const read = async (path: string, cap: number) => {
    const remaining = (options.deadline ?? Infinity) - (options.now ?? Date.now)();
    if (options.signal?.aborted || remaining <= 0)
      throw new ObservationFailure(
        options.signal?.aborted ? "cancelled" : "budget",
        "GitLab README observation could not start",
      );
    account.admitRequest();
    const response = await boundedDiscoveryRequest(
      {
        url: gitlabOrigin + "/api/v4/projects/" + path,
        method: "GET",
        maxRequests: 1,
        cap,
        timeout: Math.min(10000, remaining),
      },
      (input, init) => {
        const signal =
          options.signal && init?.signal
            ? AbortSignal.any([options.signal, init.signal])
            : (options.signal ?? init?.signal);
        return (options.fetch ?? fetch)(input, { ...init, ...(signal ? { signal } : {}) });
      },
    );
    if (response.status >= 200 && response.status <= 599)
      account.observeResponse(
        new Response(null, { status: response.status, headers: response.headers }),
      );
    account.consumeResponseBytes(response.bytes);
    let body: unknown;
    if (!("error" in response) && response.status === 200) {
      try {
        body = JSON.parse(response.text);
      } catch {
        // A malformed response is incomplete, so the last usable proof can survive.
      }
    }
    return { response, body };
  };

  const unavailable = (retry?: string): ReadmeModObservation => {
    const at = boundedProviderRetryTime((options.now ?? Date.now)(), retry ?? null);
    return {
      state: "unavailable",
      reason: "project-document-unobserved",
      ...(at === null ? {} : { retry_after: new Date(at).toISOString() }),
    };
  };
  const hold = (reason: string): ReadmeModObservation => ({ state: "held", reason });
  const metadata = await read(encodeURIComponent(project.slug), 256 * 1024);
  const record = metadata.body;
  if (!("error" in metadata.response) && metadata.response.status === 404)
    return { result: hold("repository-binding-unresolved") };
  if (!isRecord(record))
    return {
      result: unavailable(
        metadata.response.headers["retry-after"] ?? metadata.response.backoff_until,
      ),
    };
  if (
    typeof record.id !== "number" ||
    !Number.isSafeInteger(record.id) ||
    record.id <= 0 ||
    record.visibility !== "public" ||
    typeof record.path_with_namespace !== "string" ||
    record.path_with_namespace.toLowerCase() !== project.slug.toLowerCase() ||
    projectSlug(record.web_url)?.toLowerCase() !== project.slug.toLowerCase()
  )
    return { result: hold("repository-binding-unresolved") };

  const id = record.id;
  if (pinnedId !== undefined && pinnedId !== id)
    return { id, result: hold("project-repository-id-changed") };
  if (record.readme_url === null)
    return {
      id,
      result: {
        state: "observed",
        repository_id: id,
        path: "",
        blob: "",
        destinations: [],
        ambiguities: [],
      },
    };
  if (
    typeof record.default_branch !== "string" ||
    !record.default_branch ||
    typeof record.readme_url !== "string" ||
    record.readme_url.length > 1024
  )
    return { id, result: unavailable() };
  const doc = URL.parse(record.readme_url);
  const root = `/${record.path_with_namespace}/-/blob/${record.default_branch}/`;
  let path: string;
  try {
    const pathname = doc ? decodeURIComponent(doc.pathname) : "";
    if (
      doc?.origin !== gitlabOrigin ||
      doc.username ||
      doc.password ||
      doc.search ||
      doc.hash ||
      !pathname.startsWith(root)
    )
      return { id, result: hold("project-document-unverified") };
    path = pathname.slice(root.length);
  } catch {
    return { id, result: hold("project-document-path-unsupported") };
  }
  if (
    path.length > 256 ||
    !/^(?:[A-Za-z0-9_-][A-Za-z0-9_.-]*\/)*[A-Za-z0-9_-][A-Za-z0-9_.-]*$/u.test(path)
  )
    return { id, result: hold("project-document-path-unsupported") };

  let file: Awaited<ReturnType<typeof read>>;
  try {
    file = await read(
      `${id}/repository/files/${encodeURIComponent(path)}?ref=${encodeURIComponent(record.default_branch)}`,
      384 * 1024,
    );
  } catch (error) {
    if (
      !(error instanceof ObservationFailure) ||
      !["cancelled", "budget", "provider-quota"].includes(error.rule)
    )
      throw error;
    return { id, deferred: true, result: unavailable(error.retryAt ?? undefined) };
  }
  if (!isRecord(file.body))
    return {
      id,
      result: unavailable(file.response.headers["retry-after"] ?? file.response.backoff_until),
    };
  if (file.body.file_path !== path) return { id, result: unavailable() };
  return {
    id,
    result: await readmeModDocument(
      { id, slug: project.slug, provider: "gitlab" },
      { ...file.body, path, type: "file", sha: file.body.blob_id },
    ),
  };
}
