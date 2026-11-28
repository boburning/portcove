import { createHash } from "node:crypto";
import {
  MaintenanceStoreError,
  outputLimitBytes,
  runSql,
  sqlLiteral,
} from "./maintenance-store.mts";
import { isRecord } from "./runtime-values.mts";

/**
 * PostgreSQL adapter for unattended discovery collection (migration 0007).
 * Every write goes through a fenced database function that verifies the lease,
 * the restore-scoped activation generation and the expected state revision.
 */

export interface DiscoveryProviderObservation {
  provider: "github";
  provider_id: string;
  parser_version: number;
  content_sha256: string;
  repository: string;
  facts: Record<string, unknown>;
}

export type DiscoveryWatchReason =
  | "no-native-package"
  | "identity-unresolved"
  | "source-unavailable";

export interface DiscoveryWatchChange {
  provider: "github";
  provider_id: string;
  reason: DiscoveryWatchReason;
  status: "waiting" | "due" | "resolved";
  evidence_sha256: string;
  wake: string;
}

export interface DiscoveryLeaseGrant {
  revision: number;
  state: Record<string, unknown>;
  /** Digest of the stored compact continuation, before normalized hint hydration. */
  state_sha256: string;
  definition_sha256: string;
  acquisition: number;
  generation: number;
  /** Bytes the acquire read returned, for transfer accounting. */
  received_bytes?: number;
  /**
   * Set when the caller's known revision, generation and definition still match:
   * the store omitted the state and lead records, which the caller already holds.
   */
  unchanged?: true;
}

/** A committed revision the caller still holds in full, state and lead records. */
export interface DiscoveryKnownRevision {
  revision: number;
  generation: number;
  definition: string;
  /** The attempt whose commit produced this revision; unique across restores. */
  attempt: string;
}

export interface DiscoveryLease {
  scope: string;
  attempt: string;
  token: string;
}

/** Why the store refused a write; each is a resumable boundary, never evidence about a source. */
export class DiscoveryStoreRefused extends MaintenanceStoreError {
  readonly reason: "inactive" | "leased" | "stale-writer";
  constructor(reason: DiscoveryStoreRefused["reason"], message: string) {
    super(message);
    this.reason = reason;
  }
}

export interface DiscoveryStore {
  acquire(
    lease: DiscoveryLease,
    options: {
      leaseSeconds: number;
      definition: string;
      sourceRevision: string;
      runner: string;
      known?: DiscoveryKnownRevision;
      /** The reservation covers the retained grant only. */
      knownOnly?: boolean;
    },
  ): DiscoveryLeaseGrant;
  commit(
    lease: DiscoveryLease,
    expectedRevision: number,
    options: {
      definition: string;
      leaseSeconds: number;
      state: Record<string, unknown>;
      observations: readonly DiscoveryProviderObservation[];
      watches: readonly DiscoveryWatchChange[];
      /** Lead records that changed since the last commit; each carries its numeric `id`. */
      leadRecords: readonly { id: number }[];
    },
  ): { revision: number; bytes: number; received_bytes?: number };
  /** The scope's stored lead records, read after acquire. */
  loadLeadRecords(scope: string): { records: unknown[]; bytes: number };
  finish(
    lease: DiscoveryLease,
    outcome: "complete" | "partial" | "failed",
    summary: Record<string, unknown>,
  ): void;
}

export const discoveryStateDigest = (state: unknown) =>
  createHash("sha256").update(JSON.stringify(state)).digest("hex");

export function requireStoredLeadId(record: unknown): number {
  const id = isRecord(record) ? record.id : undefined;
  if (typeof id !== "number" || !Number.isSafeInteger(id) || id <= 0)
    throw new MaintenanceStoreError(
      "Invalid stored discovery lead id: expected a positive safe integer",
    );
  return id;
}

function classify(error: unknown): never {
  const message = error instanceof Error ? error.message : String(error);
  if (/portcove-discovery-inactive/u.test(message))
    throw new DiscoveryStoreRefused(
      "inactive",
      "Discovery collection is inactive on this maintenance store",
    );
  if (/portcove-discovery-leased/u.test(message))
    throw new DiscoveryStoreRefused("leased", "Another discovery worker holds this scope's lease");
  if (/portcove-discovery-stale-writer/u.test(message))
    throw new DiscoveryStoreRefused(
      "stale-writer",
      "This discovery attempt no longer holds its lease; a newer owner or restore took over",
    );
  throw error;
}

const uuid = (value: string) => `${sqlLiteral(value)}::uuid`;

/** Snapshot the serialized hints so in-place mutations by the collector cannot
 * alter the comparison baseline. Missing external state represents no hints. */
function hintBaseline(state: Record<string, unknown>) {
  const leads = isRecord(state.leads) ? state.leads : undefined;
  const external = isRecord(leads?.external) ? leads.external : undefined;
  if (external && !isRecord(external.hints))
    throw new MaintenanceStoreError("Missing complete external hints");
  return new Map(
    Object.entries(external?.hints ?? {}).map(([key, hint]) => [key, JSON.stringify(hint)]),
  );
}

export function externalHintDelta(
  before: ReadonlyMap<string, string>,
  state: Record<string, unknown>,
) {
  const after = hintBaseline(state);
  const compact = { ...state };
  if (isRecord(state.leads) && isRecord(state.leads.external)) {
    const { hints: _hints, ...external } = state.leads.external;
    compact.leads = { ...state.leads, external };
  }
  return {
    compact,
    after,
    changed: Object.fromEntries(
      [...after]
        .filter(([key, hint]) => before.get(key) !== hint)
        .map(([key, hint]) => [key, JSON.parse(hint) as unknown]),
    ),
    removed: [...before.keys()].filter((key) => !after.has(key)),
  };
}

// Only these reviewed table/column pairs may participate in seed reads.
const seedTables = {
  hints: { table: "discovery_external_hints", key: "hint_key", value: "hint" },
  leads: { table: "discovery_lead_records", key: "lead_id", value: "record" },
} as const;
type SeedRowKind = keyof typeof seedTables;
const discoveryPageRowLimit = 4096;

/** Local PostgreSQL computes fingerprints from the actual seed values, using
 * the same jsonb serialization as production. The seed is not authoritative:
 * changed/new rows come from production and absent keys are removed. */
function loadSeedRows(
  environment: NodeJS.ProcessEnv,
  seed: NodeJS.ProcessEnv,
  scope: string,
  kind: SeedRowKind,
  pageBytes: number,
): SeedRows | null {
  if (
    !seed.PGHOST?.startsWith("/") ||
    (seed.PGHOST === environment.PGHOST &&
      seed.PGPORT === environment.PGPORT &&
      seed.PGDATABASE === environment.PGDATABASE) ||
    seed.PGOPTIONS ||
    seed.PGSERVICE
  )
    throw new MaintenanceStoreError("Discovery seed must be an independent local database");
  const { table, key, value } = seedTables[kind];
  const relation = "portcove_maintenance." + table;
  const hardLimit = outputLimitBytes - 1; // Leave room for psql's trailing newline.
  const preferred = Math.min(pageBytes, hardLimit);
  const hashes = Object.create(null) as Record<string, string>;
  const rows = Object.create(null) as Record<string, unknown>;
  let after: string | undefined;
  for (;;) {
    const cursor = after === undefined ? "" : `AND ${key} > ${sqlLiteral(after)}`;
    let output: string;
    try {
      output = runSql(
        seed,
        `SET TRANSACTION READ ONLY;
        WITH entries AS (
          -- 72 bytes: brackets, two comma-space separators, and the quoted 64-digit hash.
          -- Size the key and jsonb payload as PostgreSQL serializes them.
          SELECT ${key}, ${value},
            octet_length(to_json(${key}::text)::text) + octet_length(${value}::text) + 72 AS byte_size
          FROM ${relation} WHERE scope = ${sqlLiteral(scope)} ${cursor}
          -- Use the primary-key collation so the index can supply a bounded prefix.
          ORDER BY ${key} LIMIT ${discoveryPageRowLimit}
        ), sized AS (
          SELECT ${key}, ${value},
            sum(byte_size + 2) OVER (ORDER BY ${key}) AS running,
            row_number() OVER (ORDER BY ${key}) AS position
          FROM entries
        ), page AS (
          SELECT coalesce(json_agg(json_build_array(${key}::text, ${value},
            encode(sha256(convert_to(${value}::text, 'UTF8')), 'hex'))
            ORDER BY ${key}), '[]')::text AS data
          FROM sized WHERE running <= ${preferred} - 2 OR position = 1
        ) SELECT CASE WHEN octet_length(data) <= ${hardLimit} THEN data ELSE 'null' END FROM page;`,
        { timeoutMs: 300_000 },
      ).trim();
    } catch {
      // An optional local seed cannot suppress an authoritative complete read.
      return null;
    }
    const page: unknown = JSON.parse(output);
    if (page === null) return null;
    if (!Array.isArray(page)) throw new MaintenanceStoreError("Malformed local seed rows");
    if (!page.length) break;
    for (const entry of page as unknown[]) {
      if (
        !Array.isArray(entry) ||
        typeof entry[0] !== "string" ||
        !isRecord(entry[1]) ||
        typeof entry[2] !== "string" ||
        !/^[a-f0-9]{64}$/u.test(entry[2]) ||
        Object.hasOwn(hashes, entry[0])
      )
        throw new MaintenanceStoreError("Malformed local seed fingerprint");
      const [id, value, hash] = entry as [string, Record<string, unknown>, string];
      after = id;
      hashes[id] = hash;
      rows[id] = value;
    }
  }
  return { hashes, rows };
}

type SeedRows = { hashes: Record<string, string>; rows: Record<string, unknown> };

/** Use exactly the same delta expression for the measurement and the read. */
function seededDeltaSql(scope: string, kind: SeedRowKind, hashes: Record<string, string>) {
  const { table, key, value } = seedTables[kind];
  return `WITH local AS (SELECT key, value AS sha FROM jsonb_each_text(${sqlLiteral(JSON.stringify(hashes))}::jsonb)),
    remote AS (
      SELECT ${key}::text AS key, ${value} AS value,
        encode(sha256(convert_to(${value}::text, 'UTF8')), 'hex') AS sha
      FROM portcove_maintenance.${table} WHERE scope = ${sqlLiteral(scope)}
    )
    SELECT jsonb_build_object(
      'changed', coalesce(jsonb_object_agg(r.key, r.value) FILTER (WHERE r.key IS NOT NULL), '{}'::jsonb),
      'removed', coalesce(jsonb_agg(l.key) FILTER (WHERE r.key IS NULL), '[]'::jsonb)
    ) AS data FROM local l FULL JOIN remote r USING (key) WHERE l.sha IS DISTINCT FROM r.sha`;
}

export interface DiscoverySeedPlan {
  scope: string;
  revision: number;
  generation: number;
  definition: string;
  compactBytes: number;
  hintsBytes: number;
  leadsBytes: number;
  hints: SeedRows;
  leads: SeedRows;
}

/** Read only byte counts and a revision fence, not actual production payloads.
 * Both delta estimates and the fence are derived in one MVCC statement. */
export function measureDiscoverySeed(
  environment: NodeJS.ProcessEnv,
  seed: NodeJS.ProcessEnv,
  scope: string,
  pageBytes = Math.floor(outputLimitBytes / 2),
): DiscoverySeedPlan | null {
  const hints = loadSeedRows(environment, seed, scope, "hints", pageBytes);
  const leads = loadSeedRows(environment, seed, scope, "leads", pageBytes);
  if (!hints || !leads) return null;
  const raw = runSql(
    environment,
    `SET TRANSACTION READ ONLY;
    SELECT coalesce((SELECT jsonb_build_object(
      'revision', s.revision, 'generation', a.collection_generation,
      'definition', s.definition_sha256, 'compactBytes', octet_length(s.state::text),
      'hintsBytes', (SELECT octet_length(data::text) FROM (${seededDeltaSql(scope, "hints", hints.hashes)}) h),
      'leadsBytes', (SELECT octet_length(data::text) FROM (${seededDeltaSql(scope, "leads", leads.hashes)}) l)
    ) FROM portcove_maintenance.discovery_collection_state s
      CROSS JOIN portcove_maintenance_meta.discovery_intake_activation a
      WHERE s.scope = ${sqlLiteral(scope)}), 'null'::jsonb)::text;`,
    { timeoutMs: 300_000 },
  ).trim();
  const plan: unknown = JSON.parse(raw);
  if (plan === null) return null;
  if (
    !isRecord(plan) ||
    typeof plan.definition !== "string" ||
    ![plan.revision, plan.generation, plan.compactBytes, plan.hintsBytes, plan.leadsBytes].every(
      (value) => typeof value === "number" && Number.isSafeInteger(value) && value >= 0,
    )
  )
    throw new MaintenanceStoreError("Malformed discovery seed measurement");
  if (
    Number(plan.hintsBytes) > pageBytes ||
    Number(plan.leadsBytes) > pageBytes ||
    Number(plan.compactBytes) > pageBytes
  )
    return null;
  return {
    scope,
    revision: Number(plan.revision),
    generation: Number(plan.generation),
    definition: plan.definition,
    compactBytes: Number(plan.compactBytes),
    hintsBytes: Number(plan.hintsBytes),
    leadsBytes: Number(plan.leadsBytes),
    hints,
    leads,
  };
}

export function readSeededDiscoveryRows(
  environment: NodeJS.ProcessEnv,
  seed: NodeJS.ProcessEnv,
  scope: string,
  kind: SeedRowKind,
  pageBytes: number,
  planned?: SeedRows,
): { rows: Record<string, unknown>; bytes: number } | null {
  const baseline = planned ?? loadSeedRows(environment, seed, scope, kind, pageBytes);
  if (!baseline) return null;
  const rows = Object.assign(Object.create(null) as Record<string, unknown>, baseline.rows);
  const output = runSql(
    environment,
    `SET TRANSACTION READ ONLY;
    SELECT CASE WHEN octet_length(data::text) <= ${pageBytes} THEN data ELSE 'null'::jsonb END
    FROM (${seededDeltaSql(scope, kind, baseline.hashes)}) delta;`,
    { timeoutMs: 300_000 },
  ).trim();
  const delta: unknown = JSON.parse(output);
  if (delta === null) return null;
  if (
    !isRecord(delta) ||
    !isRecord(delta.changed) ||
    !Array.isArray(delta.removed) ||
    delta.removed.some((id) => typeof id !== "string")
  )
    throw new MaintenanceStoreError("Malformed production discovery delta");
  for (const id of delta.removed as string[]) delete rows[id];
  for (const [id, row] of Object.entries(delta.changed)) rows[id] = row;
  return { rows: Object.fromEntries(Object.entries(rows)), bytes: Buffer.byteLength(output) };
}

function loadExternalHints(environment: NodeJS.ProcessEnv, scope: string, pageBytes: number) {
  const rows = Object.create(null) as Record<string, unknown>;
  let bytes = 0;
  let after: string | undefined;
  for (;;) {
    const output = runSql(
      environment,
      `SET TRANSACTION READ ONLY;
      WITH entries AS (
        SELECT hint_key, hint
        FROM portcove_maintenance.discovery_external_hints WHERE scope = ${sqlLiteral(scope)}
          ${after === undefined ? "" : `AND hint_key > ${sqlLiteral(after)}`}
        -- Match the primary key's collation for both the cursor and the prefix.
        ORDER BY hint_key LIMIT ${discoveryPageRowLimit}
      ), ordered AS (
        SELECT hint_key, hint, sum(octet_length(hint::text) + octet_length(to_jsonb(hint_key)::text) + 16)
          OVER (ORDER BY hint_key) AS running
        FROM entries
      ) SELECT coalesce(json_agg(json_build_array(hint_key, hint) ORDER BY hint_key), '[]')::text
      FROM ordered WHERE running <= ${pageBytes} OR hint_key = (SELECT min(hint_key) FROM ordered);`,
      { timeoutMs: 300_000 },
    ).trim();
    bytes += Buffer.byteLength(output);
    const page: unknown = JSON.parse(output);
    if (!Array.isArray(page)) throw new MaintenanceStoreError("Malformed discovery hints");
    if (!page.length) {
      // Page in primary-key order to use the index, then preserve the former
      // byte order for consumers of the assembled hint dictionary.
      const ordered = Object.entries(rows).sort(([left], [right]) =>
        Buffer.compare(Buffer.from(left), Buffer.from(right)),
      );
      return { rows: Object.fromEntries(ordered), bytes };
    }
    for (const row of page) {
      if (
        !Array.isArray(row) ||
        typeof row[0] !== "string" ||
        !isRecord(row[1]) ||
        Object.hasOwn(rows, row[0])
      )
        throw new MaintenanceStoreError("Malformed or duplicate discovery hint");
      after = row[0];
      rows[after] = row[1];
    }
  }
}

function attachExternalHints(state: Record<string, unknown>, hints: Record<string, unknown>) {
  if (isRecord(state.leads) && isRecord(state.leads.external)) state.leads.external.hints = hints;
  else if (Object.keys(hints).length)
    throw new MaintenanceStoreError("Discovery hints have no external continuation");
}

type DiscoveryHydrationFence = {
  lease: DiscoveryLease;
  revision: number;
  generation: number;
  plan?: DiscoverySeedPlan;
};

/** Revalidate ownership after independent paged or seeded reads. */
function verifyHydrationFence(environment: NodeJS.ProcessEnv, fence: DiscoveryHydrationFence) {
  const { lease, revision, generation } = fence;
  const output = runSql(
    environment,
    `SET TRANSACTION READ ONLY;
    SELECT EXISTS (SELECT 1 FROM portcove_maintenance.discovery_collection_state s
      CROSS JOIN portcove_maintenance_meta.discovery_intake_activation a
      WHERE s.scope = ${sqlLiteral(lease.scope)} AND s.revision = ${revision}
        AND s.lease_token = ${uuid(lease.token)} AND s.lease_generation = ${generation}
        AND a.collection_active AND a.collection_generation = ${generation}
        AND s.lease_expires_at > clock_timestamp())::text;`,
  ).trim();
  if (output !== "true")
    throw new DiscoveryStoreRefused(
      "stale-writer",
      "Discovery lease or revision moved during hydration",
    );
  return Buffer.byteLength(output);
}

export function postgresDiscoveryStore(
  environment: NodeJS.ProcessEnv,
  /** Bytes per lead-record page; half of one client command's output by default. */
  pageBytes = Math.floor(outputLimitBytes / 2),
  seed?: NodeJS.ProcessEnv,
  plan?: DiscoverySeedPlan,
): DiscoveryStore {
  // Per-adapter cache, never an independent authority. Only an exact confirmed
  // acquisition/commit can establish the baseline for the next delta.
  const baselines = new Map<
    string,
    {
      revision: number;
      attempt: string;
      generation: number;
      definition: string;
      hints: Map<string, string>;
    }
  >();
  const active = new Map<string, { attempt: string; generation: number; token: string }>();
  if (plan && !seed) throw new MaintenanceStoreError("A measured discovery plan requires a seed");
  let pendingPlan = plan;
  // A measured adapter uses its seed only for the pass admitted for that plan.
  // Later passes can use the full-read allowance even if their warm fence moves.
  const unplannedSeed = plan ? undefined : seed;
  const hydration = new Map<string, DiscoveryHydrationFence>();
  return {
    acquire(lease, options) {
      try {
        const { known, knownOnly } = options;
        const planned = pendingPlan?.scope === lease.scope ? pendingPlan : undefined;
        if (knownOnly && (!known || planned))
          throw new MaintenanceStoreError(
            "A retained-only discovery grant requires its exact revision",
          );
        if (planned) pendingPlan = undefined;
        hydration.delete(lease.scope);
        const args = `${sqlLiteral(lease.scope)}, ${uuid(lease.attempt)}, ${uuid(lease.token)},
          ${options.leaseSeconds}, ${sqlLiteral(options.definition)},
          ${sqlLiteral(options.sourceRevision)}, ${sqlLiteral(options.runner)}`;
        const acquire = planned
          ? `portcove_maintenance.discovery_acquire_planned(${args}, ${planned.revision},
              ${planned.generation}, ${sqlLiteral(planned.definition)}, ${planned.compactBytes})`
          : known
            ? `portcove_maintenance.discovery_acquire_known(${args}, ${known.revision},
                ${known.generation}, ${sqlLiteral(known.definition)}, ${uuid(known.attempt)})`
            : `portcove_maintenance.discovery_acquire_seeded(${args})`;
        // The existing fence decides whether the grant is unchanged. On a miss,
        // strip the body in PostgreSQL before it can cross the wire.
        const grantSql = knownOnly ? `(${acquire} - 'state')` : acquire;
        const output = runSql(environment, `SELECT ${grantSql}::text;`).trim();
        const grant = JSON.parse(output) as DiscoveryLeaseGrant;
        const revision = Number(grant.revision);
        const generation = Number(grant.generation);
        const fence: DiscoveryHydrationFence = {
          lease,
          revision,
          generation,
          ...(planned ? { plan: planned } : {}),
        };
        let received = Buffer.byteLength(output);
        if (!grant.unchanged) {
          try {
            if (knownOnly)
              throw new DiscoveryStoreRefused(
                "stale-writer",
                "Retained discovery revision moved; a complete read needs its own admission",
              );
            const readSeed = planned ? seed : unplannedSeed;
            const incremental = readSeed
              ? readSeededDiscoveryRows(
                  environment,
                  readSeed,
                  lease.scope,
                  "hints",
                  planned?.hintsBytes ?? pageBytes,
                  planned?.hints,
                )
              : null;
            if (planned && !incremental)
              throw new DiscoveryStoreRefused(
                "stale-writer",
                "Measured hint delta no longer fits; replan before reading",
              );
            const hints = incremental ?? loadExternalHints(environment, lease.scope, pageBytes);
            received += hints.bytes;
            attachExternalHints(grant.state, hints.rows);
            received += verifyHydrationFence(environment, fence);
            hydration.set(lease.scope, fence);
          } catch (error) {
            // Only the current owner may close a lease; preserve the original
            // hydration error if a newer writer already took ownership.
            baselines.delete(lease.scope);
            active.delete(lease.scope);
            hydration.delete(lease.scope);
            try {
              runSql(
                environment,
                `SELECT portcove_maintenance.discovery_finish(${sqlLiteral(lease.scope)}, ${uuid(lease.attempt)}, ${uuid(lease.token)}, 'failed', '{}'::jsonb);`,
              );
            } catch (finishError) {
              if (!/portcove-discovery-stale-writer/u.test(String(finishError)))
                throw new MaintenanceStoreError(
                  `Discovery hydration failed: ${String(error)}; cleanup failed: ${String(finishError)}`,
                );
            }
            throw error;
          }
        }
        const previous = baselines.get(lease.scope);
        active.set(lease.scope, { attempt: lease.attempt, generation, token: lease.token });
        if (grant.unchanged) {
          if (
            previous &&
            known &&
            previous.revision === revision &&
            previous.generation === generation &&
            previous.attempt === known.attempt &&
            previous.definition === known.definition
          )
            baselines.set(lease.scope, { ...previous, attempt: lease.attempt });
          else baselines.delete(lease.scope);
        } else {
          baselines.set(lease.scope, {
            revision,
            generation,
            attempt: lease.attempt,
            definition: grant.definition_sha256,
            hints: hintBaseline(grant.state ?? {}),
          });
        }
        return {
          ...grant,
          state: grant.state ?? {},
          revision: Number(grant.revision),
          acquisition: Number(grant.acquisition),
          generation: Number(grant.generation),
          received_bytes: received,
        };
      } catch (error) {
        return classify(error);
      }
    },
    commit(lease, expectedRevision, options) {
      const previous = baselines.get(lease.scope);
      const current = active.get(lease.scope);
      const eligible =
        previous &&
        current &&
        previous.attempt === lease.attempt &&
        current.attempt === lease.attempt &&
        current.token === lease.token &&
        previous.generation === current.generation &&
        previous.revision === expectedRevision;
      const delta = eligible ? externalHintDelta(previous.hints, options.state) : undefined;
      const nextHints = delta?.after ?? hintBaseline(options.state);
      const functionName = delta ? "discovery_commit_hint_delta" : "discovery_commit";
      const sql = `SELECT portcove_maintenance.${functionName}(${sqlLiteral(lease.scope)},
        ${uuid(lease.attempt)}, ${uuid(lease.token)}, ${expectedRevision},
        ${sqlLiteral(options.definition)}, ${sqlLiteral(JSON.stringify(delta?.compact ?? options.state))}::jsonb,
        ${options.leaseSeconds}, ${sqlLiteral(JSON.stringify(options.observations))}::jsonb,
        ${sqlLiteral(JSON.stringify(options.watches))}::jsonb,
        ${sqlLiteral(JSON.stringify(options.leadRecords))}::jsonb${
          delta
            ? `,
        ${sqlLiteral(JSON.stringify(delta.changed))}::jsonb, ${sqlLiteral(JSON.stringify(delta.removed))}::jsonb`
            : ""
        });`;
      try {
        const output = runSql(environment, sql, { timeoutMs: 300_000 });
        const revision = Number(output.trim());
        if (revision !== expectedRevision + 1)
          throw new MaintenanceStoreError("Discovery commit returned an unexpected revision");
        if (hydration.get(lease.scope)?.lease.token === lease.token) hydration.delete(lease.scope);
        if (current && current.attempt === lease.attempt && current.token === lease.token)
          baselines.set(lease.scope, {
            revision,
            attempt: lease.attempt,
            generation: current.generation,
            definition: options.definition,
            hints: nextHints,
          });
        else baselines.delete(lease.scope);
        return {
          revision,
          bytes: Buffer.byteLength(sql),
          received_bytes: Buffer.byteLength(output),
        };
      } catch (error) {
        baselines.delete(lease.scope);
        return classify(error);
      }
    },
    loadLeadRecords(scope) {
      const fence = hydration.get(scope);
      hydration.delete(scope);
      const measured = fence?.plan;
      const verify = () => {
        if (!fence) return 0;
        try {
          return verifyHydrationFence(environment, fence);
        } catch (error) {
          baselines.delete(scope);
          active.delete(scope);
          throw error;
        }
      };
      const readSeed = measured ? seed : unplannedSeed;
      const incremental =
        readSeed &&
        readSeededDiscoveryRows(
          environment,
          readSeed,
          scope,
          "leads",
          measured?.leadsBytes ?? pageBytes,
          measured?.leads,
        );
      if (measured && !incremental) {
        baselines.delete(scope);
        active.delete(scope);
        throw new DiscoveryStoreRefused(
          "stale-writer",
          "Measured lead delta no longer fits; replan before reading",
        );
      }
      if (incremental)
        return {
          records: Object.entries(incremental.rows)
            .sort(([a], [b]) => Number(a) - Number(b))
            .map(([key, row]) => {
              if (String(requireStoredLeadId(row)) !== key)
                throw new MaintenanceStoreError(
                  "Stored discovery lead id does not match its row key",
                );
              return row;
            }),
          bytes: incremental.bytes + verify(),
        };
      // Limit the indexed prefix before sizing its JSON values. The next
      // query resumes after the last returned key, even when the byte cap
      // returned fewer rows than the prefix contains.
      const records: unknown[] = [];
      let bytes = 0;
      let after = 0;
      for (;;) {
        const output = runSql(
          environment,
          `SET TRANSACTION READ ONLY;
           WITH entries AS (
             SELECT lead_id, record FROM portcove_maintenance.discovery_lead_records
             WHERE scope = ${sqlLiteral(scope)} AND lead_id > ${after}
             ORDER BY lead_id LIMIT ${discoveryPageRowLimit}
           ), ordered AS (
             SELECT lead_id, record,
               sum(octet_length(record::text) + 2) OVER (ORDER BY lead_id) AS running
             FROM entries)
           SELECT coalesce(json_agg(record ORDER BY lead_id), '[]')::text FROM ordered
           WHERE running <= ${pageBytes} - 2 OR lead_id = (SELECT min(lead_id) FROM ordered);`,
          { timeoutMs: 300_000 },
        ).trim();
        bytes += Buffer.byteLength(output);
        const page: unknown = JSON.parse(output);
        if (!Array.isArray(page))
          throw new MaintenanceStoreError("Malformed discovery lead records");
        if (page.length === 0) return { records, bytes: bytes + verify() };
        for (const record of page) {
          const id = requireStoredLeadId(record);
          if (id <= after)
            throw new MaintenanceStoreError(
              "Discovery lead records are not strictly ordered by id",
            );
          records.push(record);
          after = id;
        }
      }
    },
    finish(lease, outcome, summary) {
      if (hydration.get(lease.scope)?.lease.token === lease.token) hydration.delete(lease.scope);
      if (active.get(lease.scope)?.token === lease.token) active.delete(lease.scope);
      try {
        runSql(
          environment,
          `SELECT portcove_maintenance.discovery_finish(${sqlLiteral(lease.scope)}, ${uuid(lease.attempt)},
            ${uuid(lease.token)}, ${sqlLiteral(outcome)}, ${sqlLiteral(JSON.stringify(summary))}::jsonb);`,
        );
      } catch (error) {
        classify(error);
      }
    },
  };
}

/**
 * A consistent read-only copy of one scope's stored state and lead records,
 * taken without a lease. The records are read in pages, so the state revision
 * is read before and after; a commit in between makes the copy `moved`, and the
 * caller reads again.
 */
export function readDiscoverySnapshot(
  environment: NodeJS.ProcessEnv,
  scope: string,
  pageBytes = Math.floor(outputLimitBytes / 2),
):
  | { outcome: "empty"; bytes: number }
  | { outcome: "moved"; bytes: number }
  | {
      outcome: "read";
      revision: number;
      state: Record<string, unknown>;
      records: unknown[];
      bytes: number;
    } {
  const revisionOf = () => {
    const output = runSql(
      environment,
      `SET TRANSACTION READ ONLY;
       SELECT json_build_object(
         'revision', coalesce((SELECT revision FROM portcove_maintenance.discovery_collection_state
           WHERE scope = ${sqlLiteral(scope)}), 0),
         'generation', (SELECT collection_generation
           FROM portcove_maintenance_meta.discovery_intake_activation))::text;`,
    ).trim();
    const fence: unknown = JSON.parse(output);
    if (
      !isRecord(fence) ||
      !Number.isSafeInteger(fence.revision) ||
      !Number.isSafeInteger(fence.generation)
    )
      throw new MaintenanceStoreError("Malformed discovery snapshot fence");
    return {
      revision: Number(fence.revision),
      generation: Number(fence.generation),
      bytes: Buffer.byteLength(output),
    };
  };
  const before = revisionOf();
  if (before.revision === 0) return { outcome: "empty", bytes: before.bytes };
  const stateOutput = runSql(
    environment,
    `SET TRANSACTION READ ONLY;
     SELECT json_build_object('revision', revision, 'state', state)::text
     FROM portcove_maintenance.discovery_collection_state WHERE scope = ${sqlLiteral(scope)};`,
    { timeoutMs: 300_000 },
  ).trim();
  const hints = loadExternalHints(environment, scope, pageBytes);
  const loaded = postgresDiscoveryStore(environment, pageBytes).loadLeadRecords(scope);
  const after = revisionOf();
  const bytes =
    before.bytes + Buffer.byteLength(stateOutput) + hints.bytes + loaded.bytes + after.bytes;
  const row: unknown = JSON.parse(stateOutput);
  if (after.revision !== before.revision || after.generation !== before.generation)
    return { outcome: "moved", bytes };
  if (!isRecord(row) || !isRecord(row.state))
    throw new MaintenanceStoreError("Malformed stored discovery state");
  if (Number(row.revision) !== before.revision) return { outcome: "moved", bytes };
  attachExternalHints(row.state, hints.rows);
  return {
    outcome: "read",
    revision: before.revision,
    state: row.state,
    records: loaded.records,
    bytes,
  };
}

/** Read-only status export for the hosted researcher and the maintenance report. */
export function discoveryStatusQuery(limits: { attempts: number; responseBytes?: number }) {
  const { responseBytes } = limits;
  if (responseBytes !== undefined && (!Number.isSafeInteger(responseBytes) || responseBytes <= 0))
    throw new RangeError("Invalid discovery status response bound");
  return `SET TRANSACTION READ ONLY;${responseBytes === undefined ? "" : "\nSET LOCAL client_encoding = 'UTF8';"}
WITH upstream_seen AS (
  -- Positive historical observations, not a fresh complete owner inventory.
  SELECT DISTINCT j->>'repository_id' AS id
  FROM portcove_maintenance.collection_runs r
  JOIN portcove_maintenance.observations o USING (run_id)
  CROSS JOIN LATERAL jsonb_array_elements(
    CASE WHEN jsonb_typeof(o.payload->'sources') = 'array'
      THEN o.payload->'sources' ELSE '[]'::jsonb END) j
  WHERE r.source = 'upstream-observations' AND r.coverage IN ('complete', 'partial')
    AND j->>'provider' = 'github' AND j->>'repository_id' IS NOT NULL
), intake_seen AS (
  SELECT checkpoint#>>'{primary,repository_id}' AS id,
    bool_or(checkpoint#>>'{delivery,status}' IN ('delivered', 'existing')
      AND checkpoint#>>'{delivery,doctor,status}' = 'passed') AS verified,
    bool_or(checkpoint#>>'{delivery,status}' = 'prepared') AS prepared
  FROM portcove_maintenance.discovery_intake_candidates
  GROUP BY 1
), lead_signals AS (
  SELECT d.scope, d.lead_id, d.record->>'repository' AS repository,
    d.record->>'revision' AS revision,
    d.record->>'observed_at' AS observed_at,
    CASE WHEN d.record->>'status' IN ('pending', 'researched', 'held', 'no-change', 'canonical')
      THEN d.record->>'status' ELSE 'unknown' END AS status,
    coalesce(d.record->>'description', '') ~*
      '(^|[^[:alnum:]_])(recompilation|recompiled|decompilation|decompiled|source port|engine reimplementation|reverse engineering)($|[^[:alnum:]_])' AS port_terms,
    coalesce(d.record->>'description', '') ~*
      '(^|[^[:alnum:]_])(emulator|emulation|rom hack|modding tool|asset extractor|level editor|disassembler|compiler|framework|sdk)($|[^[:alnum:]_])' AS tooling_terms,
    coalesce(d.record->>'description', '') = '' AS missing_description,
    u.id IS NOT NULL AS upstream_seen,
    coalesce(i.verified, false) AS verified_intake,
    coalesce(i.prepared, false) AS prepared_intake
  FROM portcove_maintenance.discovery_lead_records d
  LEFT JOIN upstream_seen u ON u.id = d.lead_id::text
  LEFT JOIN intake_seen i ON i.id = d.lead_id::text
), lead_review AS (
  SELECT scope, lead_id, repository, revision, observed_at, status,
    CASE WHEN missing_description THEN 'missing-description'
      WHEN port_terms AND tooling_terms THEN 'mixed-terms'
      WHEN port_terms THEN 'port-terms'
      WHEN tooling_terms THEN 'tooling-terms'
      ELSE 'other' END AS signal,
    upstream_seen, verified_intake, prepared_intake
  FROM lead_signals
)${responseBytes === undefined ? "\nSELECT " : ", status AS MATERIALIZED (\nSELECT "}
json_build_object(
  'lead_reconciliation', json_build_object(
    'scope', 'Retained repository-level research signals only; no current canonical ownership, game scope, new intake or eligibility claim',
    'coverage', 'retained-only',
    'cohorts', coalesce((SELECT json_agg(c ORDER BY c.scope COLLATE "C", c.status,
        c.signal, c.upstream_seen, c.verified_intake, c.prepared_intake) FROM (
      SELECT scope, status, signal, upstream_seen, verified_intake, prepared_intake,
        count(*) AS leads FROM lead_review GROUP BY 1, 2, 3, 4, 5, 6) c), '[]'),
    'retained_overlap_examples', coalesce((SELECT json_agg(q ORDER BY q.scope COLLATE "C",
        q.lead_id) FROM (
      SELECT * FROM lead_review WHERE status IN ('pending', 'researched')
        AND (upstream_seen OR verified_intake OR prepared_intake)
      ORDER BY scope COLLATE "C", lead_id LIMIT 12) q), '[]'),
    'research_examples', coalesce((SELECT json_agg(q ORDER BY q.signal, q.observed_at,
        q.scope COLLATE "C", q.lead_id) FROM (
      SELECT * FROM lead_review WHERE status IN ('pending', 'researched')
        AND NOT (upstream_seen OR verified_intake OR prepared_intake)
      ORDER BY CASE signal WHEN 'port-terms' THEN 0 WHEN 'mixed-terms' THEN 1 ELSE 2 END,
        observed_at, scope COLLATE "C", lead_id LIMIT 12) q), '[]')),

  'activation', (SELECT json_build_object('active', collection_active, 'generation', collection_generation)
    FROM portcove_maintenance_meta.discovery_intake_activation),
  'scopes', coalesce((SELECT json_agg(json_build_object(
      'scope', scope, 'revision', revision, 'definition_sha256', definition_sha256,
      'state_sha256', state_sha256, 'updated_at', updated_at,
      'leased_until', lease_expires_at) ORDER BY scope COLLATE "C")
    FROM portcove_maintenance.discovery_collection_state), '[]'),
  'attempts', coalesce((SELECT json_agg(a ORDER BY a.acquisition DESC) FROM (
      SELECT attempt_id, scope, acquisition, collection_generation, source_revision, runner,
        started_at, finished_at, outcome, committed_pages, result
      FROM portcove_maintenance.discovery_collection_attempts
      ORDER BY acquisition DESC LIMIT ${limits.attempts}) a), '[]'),
  'observations', json_build_object(
    'rows', (SELECT count(*) FROM portcove_maintenance.discovery_observations),
    'subjects', (SELECT count(DISTINCT (provider, provider_id)) FROM portcove_maintenance.discovery_observations),
    'latest_attempt_new_rows', (SELECT count(*) FROM portcove_maintenance.discovery_observations o
      WHERE o.first_attempt_id = (SELECT attempt_id FROM portcove_maintenance.discovery_collection_attempts
        ORDER BY acquisition DESC LIMIT 1)),
    -- A run is every pass (attempt) with the latest attempt's runner identity.
    'latest_run_new_rows', (SELECT count(*) FROM portcove_maintenance.discovery_observations o
      JOIN portcove_maintenance.discovery_collection_attempts a ON a.attempt_id = o.first_attempt_id
      WHERE a.runner = (SELECT runner FROM portcove_maintenance.discovery_collection_attempts
        ORDER BY acquisition DESC LIMIT 1))),
  'latest_run', (SELECT json_build_object('runner', runner, 'passes', count(*),
      'committed_pages', sum(committed_pages), 'started_at', min(started_at),
      'finished_at', max(finished_at),
      'outcomes', json_agg(outcome ORDER BY acquisition))
    FROM portcove_maintenance.discovery_collection_attempts
    WHERE runner = (SELECT runner FROM portcove_maintenance.discovery_collection_attempts
      ORDER BY acquisition DESC LIMIT 1)
    GROUP BY runner),
  'watches', json_build_object(
    'by_reason', coalesce((SELECT json_object_agg(reason || ':' || status, n) FROM (
      SELECT reason, status, count(*) AS n FROM portcove_maintenance.discovery_watches
      GROUP BY reason, status) w), '{}'),
    'due', coalesce((SELECT json_agg(d) FROM (
      SELECT w.provider, w.provider_id, w.reason, w.generation, w.wake, w.updated_at,
        (SELECT o.repository FROM portcove_maintenance.discovery_observations o
          WHERE o.provider = w.provider AND o.provider_id = w.provider_id
          ORDER BY o.first_seen_at DESC LIMIT 1) AS repository
      FROM portcove_maintenance.discovery_watches w WHERE w.status = 'due'
      ORDER BY w.updated_at, w.provider_id) d), '[]'))
)::text${
    responseBytes === undefined
      ? ""
      : ` AS payload)
SELECT CASE WHEN bytes <= ${responseBytes} THEN payload
  ELSE json_build_object('required_bytes', bytes)::text END
FROM status CROSS JOIN LATERAL (SELECT octet_length(convert_to(payload, 'UTF8')) AS bytes) size`
  };`;
}
