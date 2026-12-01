/** Serving the chunked listing manifest's digest-named objects (design 3.7,
 * "Assemble and publish"). Objects are outside TUF: the signed manifest names
 * each one by stored SHA-256 and length, and readers check both. This module
 * carries the objects a publication added from preparation to the Pages
 * overlay, refuses a publication whose signed manifest names an object that
 * would not be served, and lists every object for anonymous readback. */
import { createHash } from "node:crypto";
import { existsSync, lstatSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { servedPolicyVersion } from "./catalog-body-window.mts";
import { listingManifestMaximum, listingManifestTarget } from "./listing-directory-carrier.mts";
import { readControllerToolFile } from "./release-controller-tools.mts";
import { isRecord } from "./runtime-values.mts";

/** `portcove_listing_carrier::manifest::OBJECT_DIRECTORY`, relative to the
 * served `catalog/` directory (a sibling of `targets/`). */
export const listingObjectDirectory = "objects/sha256";
export const listingObjectSuffix = ".jsonl.gz";
/** The carried objects and the identity of the manifest that names them. */
export const listingObjectsWork = "listing-objects";
const identityFile = "manifest.json";
const digest = /^[0-9a-f]{64}$/u;
/** `MAX_STORED_OBJECT_BYTES` bounds each object; this is a structural cap. */
const objectMaximum = 64 * 1024 ** 2;
const sha256 = (bytes: Buffer) => createHash("sha256").update(bytes).digest("hex");

export const listingObjectPath = (sha: string) =>
  `${listingObjectDirectory}/${sha}${listingObjectSuffix}`;

/** Every object a manifest names, with its stored length. The release-tools
 * encoder and Core inspection validate the rest of the manifest. */
export function manifestObjects(bytes: Buffer): Map<string, number> {
  const manifest: unknown = JSON.parse(bytes.toString("utf8"));
  const objects = new Map<string, number>();
  const add = (entry: unknown) => {
    if (
      !isRecord(entry) ||
      typeof entry.sha256 !== "string" ||
      !digest.test(entry.sha256) ||
      !Number.isSafeInteger(entry.length) ||
      Number(entry.length) < 1 ||
      Number(entry.length) > objectMaximum ||
      (objects.has(entry.sha256) && objects.get(entry.sha256) !== entry.length)
    )
      throw new Error("Listing manifest names an invalid object");
    objects.set(entry.sha256, Number(entry.length));
  };
  if (!isRecord(manifest) || manifest.manifest_schema !== 1 || !Array.isArray(manifest.streams))
    throw new Error("Listing manifest shape differs");
  for (const stream of manifest.streams as unknown[]) {
    if (!isRecord(stream) || !Array.isArray(stream.chunks))
      throw new Error("Listing manifest stream shape differs");
    for (const chunk of stream.chunks as unknown[]) add(chunk);
  }
  add(manifest.freshness);
  if (
    !isRecord(manifest.aggregate) ||
    manifest.aggregate.objects !== objects.size + countRepeats(manifest)
  )
    throw new Error("Listing manifest object count differs");
  return objects;
}

/** Chunks with identical bytes share one object but are counted per entry. */
function countRepeats(manifest: Record<string, unknown>) {
  const names = [
    ...(manifest.streams as Record<string, unknown>[]).flatMap((stream) =>
      (stream.chunks as Record<string, unknown>[]).map((chunk) => chunk.sha256),
    ),
    (manifest.freshness as Record<string, unknown>).sha256,
  ];
  return names.length - new Set(names).size;
}

type Identity = { sha256: string; bytes: number };

function readIdentity(file: string): Identity {
  const value: unknown = JSON.parse(readFileSync(file, "utf8"));
  if (
    !isRecord(value) ||
    value.schema_version !== 1 ||
    value.target !== listingManifestTarget ||
    typeof value.sha256 !== "string" ||
    !digest.test(value.sha256) ||
    !Number.isSafeInteger(value.bytes) ||
    Number(value.bytes) < 1 ||
    Number(value.bytes) > listingManifestMaximum
  )
    throw new Error("Carried listing manifest identity differs");
  return { sha256: value.sha256, bytes: Number(value.bytes) };
}

async function readObject(file: string, sha: string, length: number) {
  const bytes = await readControllerToolFile(file, length);
  if (bytes.length !== length || sha256(bytes) !== sha)
    throw new Error(`Listing object differs from the signed manifest: ${sha}`);
  return bytes;
}

/** Preparation: carry the staged manifest's encoded objects into the catalog
 * work directory (the overlay writes only those not yet served). A publication without a manifest carries nothing. */
export async function stageListingObjects(options: {
  /** The observation preparation output directory (holds `report.json`). */
  observation: string;
  bundle: string;
  work: string;
}) {
  const destination = path.join(options.work, listingObjectsWork);
  if (existsSync(destination)) throw new Error("Carried listing objects already exist");
  const report: unknown = JSON.parse(
    readFileSync(path.join(options.observation, "report.json"), "utf8"),
  );
  if (!isRecord(report)) throw new Error("Observation report differs");
  const staged = path.join(options.bundle, listingManifestTarget);
  const reported = report.listing_manifest;
  if (reported === undefined) {
    if (existsSync(staged)) throw new Error("A staged listing manifest has no report");
    return { manifest: null, carried: 0 };
  }
  const bytes = await readControllerToolFile(staged, listingManifestMaximum);
  if (
    !isRecord(reported) ||
    reported.target !== listingManifestTarget ||
    reported.sha256 !== sha256(bytes) ||
    reported.bytes !== bytes.length
  )
    throw new Error("Staged listing manifest differs from its report");
  const objects = manifestObjects(bytes);
  let source: string | null = null;
  if (reported.object_root !== undefined) {
    if (
      typeof reported.object_root !== "string" ||
      path.isAbsolute(reported.object_root) ||
      reported.object_root.split(/[\\/]/u).includes("..")
    )
      throw new Error("Listing object root differs");
    source = path.join(
      options.observation,
      reported.object_root,
      "catalog",
      listingObjectDirectory,
    );
  } else if (reported.source !== "renewal" && reported.source !== "unchanged-compact") {
    throw new Error("A new listing manifest has no objects");
  }
  mkdirSync(path.join(destination, listingObjectDirectory), { recursive: true });
  let carried = 0;
  for (const [sha, length] of objects) {
    const file = source && path.join(source, `${sha}${listingObjectSuffix}`);
    // An object absent here must already be served; the overlay proves it.
    if (!file || !existsSync(file)) continue;
    writeFileSync(
      path.join(destination, listingObjectPath(sha)),
      await readObject(file, sha, length),
      {
        flag: "wx",
      },
    );
    carried += 1;
  }
  writeFileSync(
    path.join(destination, identityFile),
    `${JSON.stringify({ schema_version: 1, target: listingManifestTarget, sha256: sha256(bytes), bytes: bytes.length })}\n`,
    { flag: "wx" },
  );
  return { manifest: sha256(bytes), carried };
}

/** The manifest this repository's current signed `official-policy` version
 * names, or null. Signed metadata, not carried state, decides whether objects
 * must be served, so a missing carry can never pass silently. */
export function signedListingManifest(repository: string): Identity | null {
  const read = (file: string): unknown =>
    JSON.parse(readFileSync(path.join(repository, "metadata", file), "utf8"));
  const policy = read(`${servedPolicyVersion(read)}.official-policy.json`);
  const targets =
    isRecord(policy) && isRecord(policy.signed) && isRecord(policy.signed.targets)
      ? policy.signed.targets
      : undefined;
  if (!targets) throw new Error("Signed official-policy metadata is malformed");
  const entry = targets[listingManifestTarget];
  if (entry === undefined) return null;
  const sha = isRecord(entry) && isRecord(entry.hashes) ? entry.hashes.sha256 : undefined;
  if (
    !isRecord(entry) ||
    typeof sha !== "string" ||
    !digest.test(sha) ||
    !Number.isSafeInteger(entry.length) ||
    Number(entry.length) < 1 ||
    Number(entry.length) > listingManifestMaximum
  )
    throw new Error("Signed listing manifest descriptor is malformed");
  return { sha256: sha, bytes: Number(entry.length) };
}

/** The signed manifest's bytes from the assembled repository, bound to its
 * verified inventory. */
async function signedManifestBytes(
  repository: string,
  assembled: ReadonlyMap<string, { bytes: number; sha256: string }> | null,
  identity: Identity,
) {
  const name = `targets/${identity.sha256}.${listingManifestTarget}`;
  const entry = assembled?.get(name);
  if (assembled && (!entry || entry.sha256 !== identity.sha256 || entry.bytes !== identity.bytes))
    throw new Error("Signed listing manifest is not in the assembled receipt");
  const bytes = await readControllerToolFile(path.join(repository, name), identity.bytes);
  if (bytes.length !== identity.bytes || sha256(bytes) !== identity.sha256)
    throw new Error("Signed listing manifest differs from its descriptor");
  return bytes;
}

/** Overlay: serve every object the signed manifest names. The carried state
 * must belong to exactly that manifest. A served object must match its digest
 * and length; a new one is written once; a missing one fails the publication
 * before anything is pushed. Returns the written paths. */
export async function overlayListingObjects(
  prior: string,
  repository: string,
  assembled: ReadonlyMap<string, { bytes: number; sha256: string }>,
  carried: string,
) {
  const signed = signedListingManifest(repository);
  const identityPath = path.join(carried, identityFile);
  const identity = existsSync(identityPath) ? readIdentity(identityPath) : null;
  if (!signed) {
    if (identity) throw new Error("Carried listing objects name a manifest this run did not sign");
    return { written: [] as string[], bytes: 0 };
  }
  if (!identity || identity.sha256 !== signed.sha256 || identity.bytes !== signed.bytes)
    throw new Error("The signed listing manifest's objects were not carried to the overlay");
  const manifest = await signedManifestBytes(repository, assembled, signed);
  const written: string[] = [];
  let bytes = 0;
  for (const [sha, length] of manifestObjects(manifest)) {
    const name = listingObjectPath(sha);
    const served = path.join(prior, name);
    if (existsSync(served)) {
      if (!lstatSync(served).isFile())
        throw new Error(`Served listing object is not a file: ${sha}`);
      await readObject(served, sha, length);
      continue;
    }
    const staged = path.join(carried, name);
    if (!existsSync(staged))
      throw new Error(`Signed listing manifest names an object that would not be served: ${sha}`);
    const object = await readObject(staged, sha, length);
    mkdirSync(path.dirname(served), { recursive: true });
    writeFileSync(served, object, { flag: "wx" });
    written.push(name);
    bytes += object.length;
  }
  return { written, bytes };
}

/** Readback lines (`path sha256 bytes`) for the signed manifest and every
 * object it names, relative to the Pages root. */
export async function listingObjectsReadback(work: string) {
  const repository = path.join(work, "repository");
  const signed = signedListingManifest(repository);
  if (!signed) return [];
  const manifest = await signedManifestBytes(repository, null, signed);
  return [
    `catalog/targets/${signed.sha256}.${listingManifestTarget} ${signed.sha256} ${signed.bytes}`,
    ...[...manifestObjects(manifest)].map(
      ([sha, length]) => `catalog/${listingObjectPath(sha)} ${sha} ${length}`,
    ),
  ];
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [command, ...rest] = process.argv.slice(2);
  const { values } = parseArgs({
    args: rest,
    options: {
      observation: { type: "string" },
      bundle: { type: "string" },
      work: { type: "string" },
    },
  });
  if (command === "stage") {
    if (!values.observation || !values.bundle || !values.work)
      throw new Error("stage requires --observation, --bundle and --work");
    const result = await stageListingObjects({
      observation: values.observation,
      bundle: values.bundle,
      work: values.work,
    });
    console.log(
      result.manifest
        ? `Carried ${result.carried} new listing objects for manifest ${result.manifest}.`
        : "No listing manifest is staged.",
    );
  } else if (command === "readback") {
    if (!values.work) throw new Error("readback requires --work");
    for (const line of await listingObjectsReadback(values.work)) console.log(line);
  } else throw new Error("Usage: catalog-listing-objects.mts stage|readback");
}
