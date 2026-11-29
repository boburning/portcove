import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { link, mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { prepareApplicationBuildInputs } from "./application-release-build-inputs.mts";
import {
  applicationPackageNames,
  inspectApplicationBuildInputs,
  inspectApplicationPackageBytes,
} from "./application-release-artifacts.mts";

const expected = {
  source_commit: "a".repeat(40),
  source_tree: "b".repeat(40),
  version: "0.1.0-alpha.3",
  control_commit: "c".repeat(40),
  control_ref: "refs/tags/portcove-production-controller-windows-upstream-v1",
  run_id: "41800000001",
  package_attempt: 1,
};

void test("committed public inputs reproduce the appointed configuration without a remote configuration publication", async () => {
  const root = await mkdtemp(path.join(tmpdir(), "application-inputs-"));
  try {
    const result = await prepareApplicationBuildInputs(
      path.join(root, "public"),
      expected.control_commit,
    );
    inspectApplicationBuildInputs(result.receipt, expected.control_commit);
    const bytes = await readFile(result.environment.PORTCOVE_RELEASE_PUBLIC_TAURI_CONFIGURATION);
    assert.equal(
      createHash("sha256").update(bytes).digest("hex"),
      "285912b604b05815a1f8932651926b756b16d92005384766e5c19fcc028013f0",
    );
    assert.ok(path.isAbsolute(result.environment.PORTCOVE_APPLICATION_UPDATE_BUNDLED_ROOT_FILE));
    for (const change of [
      { control_commit: "d".repeat(40) },
      { schema_version: 2 },
      { authority: "production" },
      { root_sha256: "d".repeat(64) },
      { payload_public_key_sha256: "d".repeat(64) },
      { tauri_configuration_sha256: "d".repeat(64) },
      { metadata_url: "https://example.com/metadata/" },
    ])
      assert.throws(() =>
        inspectApplicationBuildInputs({ ...result.receipt, ...change }, expected.control_commit),
      );
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

void test("package manifest binds actual bytes and refuses hardlinks or mismatched build authority", async () => {
  const root = await mkdtemp(path.join(tmpdir(), "application-package-"));
  try {
    const publicInputs = await prepareApplicationBuildInputs(
      path.join(root, "public"),
      expected.control_commit,
    );
    const directory = path.join(root, "package");
    await mkdir(directory);
    for (const name of applicationPackageNames(expected.version)) {
      const bytes =
        name === "build-inputs.json"
          ? JSON.stringify(publicInputs.receipt)
          : name === "sbom.spdx.json"
            ? JSON.stringify({ spdxVersion: "SPDX-2.3", packages: [{ name: "inert test" }] })
            : `inert bytes; never executed: ${name}`;
      await writeFile(path.join(directory, name), bytes);
    }
    const before = await inspectApplicationPackageBytes(directory, expected);
    const payload = `Portcove_${expected.version}_x64-setup.exe`;
    await writeFile(path.join(directory, payload), "changed inert bytes");
    const after = await inspectApplicationPackageBytes(directory, expected);
    assert.notEqual(
      before.files.find((file) => file.filename === payload)?.sha256,
      after.files.find((file) => file.filename === payload)?.sha256,
    );
    await link(path.join(directory, payload), path.join(root, "hardlink"));
    await assert.rejects(inspectApplicationPackageBytes(directory, expected));
    await rm(path.join(root, "hardlink"));
    await assert.rejects(
      inspectApplicationPackageBytes(directory, { ...expected, control_commit: "d".repeat(40) }),
    );
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
