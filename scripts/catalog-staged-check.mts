import { checkModEcosystemRegistry, modEcosystemRegistryName } from "./mod-ecosystems.mts";
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  checkedCurrentCatalog,
  serializeCurrentCatalog,
  reviewCompatibilityFixture,
  assembleCatalogRecords,
  checkedAuthoredPort,
  parseCatalogSource,
} from "./catalog-authoring.mts";
import { errorMessage } from "./runtime-values.mts";
import {
  enrollmentTable,
  factsTableName,
  serializeEnrollmentTable,
} from "./catalog-generated-registration.mts";
import { generatedCatalogOutputs } from "./catalog-generated-outputs.mts";

const root = fileURLToPath(new URL("../", import.meta.url));
export const catalogCoherenceInputs = [
  "catalog.json",
  "catalog-schema1-fixture.json",
  "catalog-legacy-additions-fixture.json",
  "catalog-shared.json",
  "listings.json",
].map((name) => `crates/portcove-core/catalog/${name}`);
export const catalogPortSourcePrefix = "crates/portcove-core/catalog/ports/";
/** Optional reviewed input the generator reads when present. */
export const catalogModEcosystemInput = `crates/portcove-core/catalog/${modEcosystemRegistryName}`;
/** Optional generated facts the generator reads to register listing-only ports. */
export const catalogPackageFactsInput = `crates/portcove-core/catalog/${factsTableName}`;
/** Every committed file that `generate-catalog.mts` writes; none is an authoring source. */
export const generatedCatalogAggregates: readonly string[] = Object.values(generatedCatalogOutputs);
/** The generated registration table, compared with the staged sources it derives from. */
export const catalogGeneratedRegistration = generatedCatalogOutputs.generatedRegistration;

function runGit(cwd: string, args: readonly string[]) {
  const result = spawnSync("git", args, {
    cwd,
    encoding: "utf8",
    windowsHide: true,
    maxBuffer: 8 * 1024 * 1024,
  });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`git ${args[0]} failed: ${result.stderr.trim()}`);
  return result.stdout;
}

function regenerateCatalog(cwd: string) {
  const result = spawnSync(
    process.execPath,
    [fileURLToPath(new URL("./generate-catalog.mts", import.meta.url))],
    { cwd, encoding: "utf8", windowsHide: true, maxBuffer: 8 * 1024 * 1024 },
  );
  if (result.error) throw result.error;
  if (result.status !== 0)
    throw new Error(
      `Catalog regeneration failed; aggregates stay unmerged. ${result.stderr.trim()}`.trim(),
    );
}

/**
 * Resolve merge/rebase conflicts in generated catalog aggregates deterministically
 * from the authored sources. Source conflicts are never resolved here: they need
 * review, and the aggregates cannot be derived from conflicted sources.
 */
export function resolveCatalogAggregateConflicts(
  cwd = root,
  regenerate: (cwd: string) => void = regenerateCatalog,
) {
  const unmerged = [
    ...new Set(
      runGit(cwd, ["ls-files", "--unmerged", "-z"])
        .split("\0")
        .filter(Boolean)
        .map((entry) => entry.slice(entry.indexOf("\t") + 1)),
    ),
  ];
  if (!unmerged.length) return { resolved: [] as string[] };
  const sources = unmerged.filter((file) => !generatedCatalogAggregates.includes(file));
  if (sources.length)
    throw new Error(
      `Resolve and stage these conflicted paths first, then rerun: ${sources.join(", ")}`,
    );
  regenerate(cwd);
  runGit(cwd, ["add", "--", ...generatedCatalogAggregates]);
  return { resolved: unmerged };
}

export function checkStagedCatalog(cwd = root) {
  const git = (...args: string[]) => {
    const result = spawnSync("git", args, {
      cwd,
      encoding: "utf8",
      windowsHide: true,
      maxBuffer: 8 * 1024 * 1024,
    });
    if (result.error) throw result.error;
    if (result.status !== 0) throw new Error("Cannot read indexed catalog inputs");
    return result.stdout;
  };
  const changed = git("diff", "--cached", "--name-only", "--no-renames", "-z").split("\0");
  if (
    !changed.some(
      (file) =>
        catalogCoherenceInputs.includes(file) ||
        file === catalogModEcosystemInput ||
        file === catalogPackageFactsInput ||
        file === catalogGeneratedRegistration ||
        file.startsWith(catalogPortSourcePrefix),
    )
  )
    return { checked: false };
  if (git("ls-files", "--unmerged", "-z")) throw new Error("Cannot inspect an unmerged index");
  const snapshot = () =>
    git(
      "ls-files",
      "--stage",
      "-z",
      "--",
      ...catalogCoherenceInputs,
      catalogModEcosystemInput,
      catalogPackageFactsInput,
      catalogGeneratedRegistration,
      catalogPortSourcePrefix,
    );
  const before = snapshot();
  const blobs = new Map<string, string>();
  for (const entry of before.split("\0").filter(Boolean)) {
    const match = /^(100644|100755) ([a-f0-9]{40,64}) 0\t(.+)$/u.exec(entry);
    if (!match || !match[2] || !match[3] || blobs.has(match[3]))
      throw new Error("Catalog index requires unique regular stage-zero inputs");
    blobs.set(match[3], match[2]);
  }
  // One process for the complete indexed snapshot. Per-record spawning would
  // make the authoring split increasingly expensive as the directory grows.
  const objects = [...new Set(blobs.values())];
  const batch = spawnSync("git", ["cat-file", "--batch"], {
    cwd,
    input: `${objects.join("\n")}\n`,
    windowsHide: true,
    // This aggregate includes the generated catalog, the listing directory
    // and their authored inputs, plus independent historical fixtures.
    maxBuffer: 64 * 1024 * 1024,
  });
  if (batch.error) throw batch.error;
  if (batch.status !== 0) throw new Error("Cannot read indexed catalog blobs");
  const contents = new Map<string, string>();
  let offset = 0;
  for (const oid of objects) {
    const end = batch.stdout.indexOf(10, offset);
    if (end < offset) throw new Error("Malformed indexed catalog blob header");
    const header = batch.stdout.subarray(offset, end).toString("ascii");
    const match = /^([a-f0-9]{40,64}) blob ([0-9]+)$/u.exec(header);
    const size = Number(match?.[2]);
    if (
      match?.[1] !== oid ||
      !Number.isSafeInteger(size) ||
      size < 0 ||
      end + size + 1 >= batch.stdout.length ||
      batch.stdout[end + size + 1] !== 10
    )
      throw new Error("Malformed indexed catalog blob content");
    contents.set(oid, batch.stdout.subarray(end + 1, end + size + 1).toString("utf8"));
    offset = end + size + 2;
  }
  if (offset !== batch.stdout.length) throw new Error("Unexpected indexed catalog blob output");
  const inputs = catalogCoherenceInputs.map((file) => {
    const blob = blobs.get(file);
    if (!blob) throw new Error("Required indexed catalog input is missing");
    return contents.get(blob);
  });
  const [embedded, legacy, additions, shared, listings] = inputs;
  if (
    embedded === undefined ||
    legacy === undefined ||
    additions === undefined ||
    shared === undefined ||
    listings === undefined
  )
    throw new Error("Incomplete indexed catalog inputs");
  const current = checkedCurrentCatalog(JSON.parse(embedded));
  const records = [...blobs.entries()]
    .filter(([file]) => file.startsWith(catalogPortSourcePrefix))
    .map(([file, blob]) => {
      const name = file.slice(catalogPortSourcePrefix.length);
      if (!/^[a-z0-9-]+\.json$/u.test(name))
        throw new Error("Indexed catalog port source requires one JSON file per stable ID");
      const content = contents.get(blob);
      if (content === undefined) throw new Error("Required indexed port blob is missing");
      return checkedAuthoredPort(parseCatalogSource(content), name.slice(0, -5));
    });
  const ecosystemBlob = blobs.get(catalogModEcosystemInput);
  const ecosystems = ecosystemBlob === undefined ? undefined : contents.get(ecosystemBlob);
  const factsBlob = blobs.get(catalogPackageFactsInput);
  const facts = factsBlob === undefined ? undefined : contents.get(factsBlob);
  const assembled = assembleCatalogRecords(
    parseCatalogSource(shared),
    records,
    facts === undefined ? undefined : parseCatalogSource(facts),
    ecosystems === undefined ? undefined : checkModEcosystemRegistry(JSON.parse(ecosystems)),
  );
  if (serializeCurrentCatalog(assembled.catalog) !== embedded)
    throw new Error(
      "Indexed embedded catalog is stale; generate and stage matching source records",
    );
  if (`${JSON.stringify(assembled.directory, null, 2)}\n` !== listings)
    throw new Error(
      "Indexed listing projection is stale; generate and stage matching listing bytes",
    );
  const registrationBlob = blobs.get(catalogGeneratedRegistration);
  // The generator always writes the table; a staged deletion is not a source edit.
  if (registrationBlob === undefined && changed.includes(catalogGeneratedRegistration))
    throw new Error(
      "Indexed generated registration table was removed; generate and stage it again",
    );
  if (
    registrationBlob !== undefined &&
    serializeEnrollmentTable(enrollmentTable(assembled.generation)) !==
      contents.get(registrationBlob)
  )
    throw new Error(
      "Indexed generated registration table is stale; generate and stage matching bytes",
    );
  // As in generate-catalog.mts: generated registrations are reviewed through
  // their own gate, not the independent compatibility fixture.
  const generated = new Set(assembled.generation.enrollments.map(({ port_id }) => port_id));
  const compatibility = reviewCompatibilityFixture(
    { ...current, ports: current.ports.filter(({ id }) => !generated.has(id)) },
    JSON.parse(legacy),
    Buffer.from(additions),
  );
  if (compatibility.status !== "matched")
    throw new Error("Indexed compatibility fixture requires independent review");
  if (snapshot() !== before) throw new Error("Indexed catalog changed during coherence check");
  return { checked: true };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const mode = process.argv.slice(2).join(" ");
    if (mode === "--resolve-conflicts") {
      const { resolved } = resolveCatalogAggregateConflicts();
      console.log(
        resolved.length
          ? `Regenerated and staged conflicted aggregates: ${resolved.join(", ")}`
          : "No conflicted catalog aggregates",
      );
    } else if (mode !== "--staged")
      throw new Error("usage: catalog-staged-check.mts --staged | --resolve-conflicts");
    else if (checkStagedCatalog().checked) console.log("Indexed catalog coherence: matched");
  } catch (error) {
    console.error(errorMessage(error));
    process.exitCode = 1;
  }
}
