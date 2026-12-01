import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vite-plus/test";
import { BackupHistory } from "../../components/BackupHistory";
import { failureReport, portDefinition } from "../../test-fixtures";
import { automaticSnapshotLabel } from "./snapshot-label";

const port = portDefinition();

describe("backup history presentation", () => {
  it("keeps older backups reachable without expanding the detail panel by default", () => {
    const backups = Array.from({ length: 4 }, (_, index) => ({
      id: `backup-${index}`,
      port_id: port.id,
      path: `backups/sample/${index}`,
      created_at: index + 1,
      file_count: 1,
      size: 1024,
      sha256: `${index}`.repeat(64),
    }));
    const html = renderToStaticMarkup(
      <BackupHistory backups={backups} restore={vi.fn()} remove={vi.fn()} />,
    );
    expect(html).toContain("Backups");
    expect(html).toContain("Backups include saves and settings managed by Portcove.");
    expect(html).toContain("4 backups");
    expect(html).toContain("Show 1 older");
    expect(html).toMatch(/<button[^>]*data-variant="ghost"[^>]*>[^]*?Show 1 older<\/button>/u);
    expect(html).not.toContain("backup-expander");
    for (const backup of backups.slice(0, 3))
      expect(html).toContain(
        `aria-label="Technical details for backup from ${new Date(backup.created_at * 1000).toLocaleString()}"`,
      );
    expect(html).not.toContain("3333333333");
  });

  it("marks the most recent backup only after a complete, current read", () => {
    const backups = [3, 9, 5].map((created, index) => ({
      id: `backup-${index}`,
      port_id: port.id,
      path: `backups/sample/${index}`,
      created_at: created,
      file_count: 1,
      size: 1024,
      sha256: `${index}`.repeat(64),
    }));
    const render = (status: "current" | "failed", problems = 0) =>
      renderToStaticMarkup(
        <BackupHistory
          backups={backups}
          restore={vi.fn()}
          remove={vi.fn()}
          readState={{ status, hasInventory: true }}
          problems={Array.from(
            { length: problems },
            () => ({ path: "x", reason: "unreadable" }) as never,
          )}
        />,
      );
    const current = render("current");
    expect(current.match(/data-most-recent-backup/gu)).toHaveLength(1);
    expect(current).toMatch(/data-backup-id="backup-1"[^]*?data-most-recent-backup/u);
    expect(render("failed")).not.toContain("data-most-recent-backup");
    expect(render("current", 1)).not.toContain("data-most-recent-backup");
  });

  it("uses count-aware backup wording and keeps checksum identity in technical details", () => {
    const backup = {
      id: "backup-1",
      port_id: port.id,
      path: "backups/sample/backup-1",
      created_at: 1,
      file_count: 1,
      size: 1024,
      sha256: "a".repeat(64),
    };
    const empty = renderToStaticMarkup(
      <BackupHistory backups={[]} restore={vi.fn()} remove={vi.fn()} />,
    );
    const populated = renderToStaticMarkup(
      <BackupHistory backups={[backup]} restore={vi.fn()} remove={vi.fn()} />,
    );
    expect(empty).toContain("No backups yet");
    expect(empty).not.toContain("snapshot");
    expect(populated).toContain("1 backup");
    expect(populated).toContain("1 file · 1.0 KiB");
    expect(populated).toContain("Technical details");
    expect(populated).toContain('aria-label="Technical details for backup from ');
    const [technicalDetails] = populated.match(/<details>[^]*?<\/details>/u) ?? [];
    expect(technicalDetails).toMatch(/class="backup-checksum(?: |")/u);
    expect(technicalDetails).toContain(backup.sha256);
    expect(populated).not.toContain(`${backup.sha256.slice(0, 10)}…`);
  });

  it("names unrecognized files a backup keeps and that restore leaves them out", () => {
    const backup = {
      id: "backup-1",
      port_id: port.id,
      path: "backups/sample/backup-1",
      created_at: 1,
      file_count: 1,
      size: 1024,
      sha256: "a".repeat(64),
    };
    const plain = renderToStaticMarkup(
      <BackupHistory backups={[backup]} restore={vi.fn()} remove={vi.fn()} />,
    );
    const withUnknown = renderToStaticMarkup(
      <BackupHistory
        backups={[{ ...backup, unknown_file_count: 2 }]}
        restore={vi.fn()}
        remove={vi.fn()}
      />,
    );
    expect(plain).not.toContain("didn&#x27;t install");
    expect(withUnknown).toContain("Also keeps 2 files Portcove didn&#x27;t install.");
    expect(withUnknown).toContain("Restoring this backup doesn&#x27;t put them back.");
  });

  it("allows restore only for rows containing saves when the inventory is restorable", () => {
    const savedData = {
      id: "saved-data",
      port_id: port.id,
      path: "backups/sample/saved-data",
      created_at: 1,
      file_count: 1,
      size: 1024,
      sha256: "a".repeat(64),
    };
    const unknownOnly = {
      ...savedData,
      id: "unknown-only",
      path: "backups/sample/unknown-only",
      created_at: 2,
      file_count: 0,
      unknown_file_count: 1,
    };
    const html = renderToStaticMarkup(
      <BackupHistory
        backups={[unknownOnly, savedData]}
        restoreAssessment={{
          action: "backup_restore",
          availability: "allowed",
          reason: "available",
        }}
        restore={vi.fn()}
        remove={vi.fn()}
      />,
    );
    const unknownRow = html.split('data-backup-id="unknown-only"')[1]?.split("data-backup-id=")[0];
    const savedRow = html.split('data-backup-id="saved-data"')[1]?.split("data-backup-id=")[0];
    expect(unknownRow).toMatch(
      /<button(?=[^>]*data-backup-action="restore")(?=[^>]*\sdisabled="")[^>]*>/u,
    );
    expect(savedRow).toMatch(
      /<button(?=[^>]*data-backup-action="restore")(?![^>]*\sdisabled="")[^>]*>/u,
    );
  });

  it("keeps verified backups listed but blocks actions during required recovery", () => {
    const backups = [
      {
        id: "backup-1",
        port_id: port.id,
        path: "backups/sample/backup-1",
        created_at: 1,
        file_count: 2,
        size: 1024,
        sha256: "a".repeat(64),
      },
    ];
    const html = renderToStaticMarkup(
      <BackupHistory
        backups={backups}
        state="recovery_required"
        problems={[
          {
            kind: "recovery_required",
            backup_id: null,
            operation_id: "operation-1",
            path: "backups/sample/.deleting-operation-1",
            message: "Deletion was interrupted.",
            proposed_action: "Restart Portcove, then review doctor output.",
          },
        ]}
        restore={vi.fn()}
        remove={vi.fn()}
      />,
    );
    expect(html).toContain("Backup recovery required");
    expect(html).toContain("1 backup");
    expect(html).toContain(
      "Available backups remain listed, but restoring and deleting require recovery to finish.",
    );
    const actionButtons = Array.from(html.matchAll(/<button[^>]*>/gu), ([opening]) => opening);
    expect(actionButtons).toHaveLength(2);
    for (const opening of actionButtons) expect(opening).toContain('disabled=""');
    expect(html).toContain("What to do next");
    expect(html.indexOf("Restart Portcove, then check your backups again.")).toBeLessThan(
      html.indexOf("<details"),
    );
    expect(html.indexOf("Restart Portcove, then review doctor output.")).toBeGreaterThan(
      html.indexOf("<details"),
    );
    expect(html).toContain("Technical details");
    expect(html).toContain("Deletion was interrupted");
    expect(html).toContain("Restore");
  });

  it("leaves verified backups actionable when another inventory entry is degraded", () => {
    const html = renderToStaticMarkup(
      <BackupHistory
        backups={[
          {
            id: "backup-1",
            port_id: port.id,
            path: "backups/sample/backup-1",
            created_at: 1,
            file_count: 1,
            size: 1024,
            sha256: "a".repeat(64),
          },
        ]}
        state="degraded"
        restoreAssessment={{
          action: "backup_restore",
          availability: "allowed",
          reason: "available",
        }}
        problems={[
          {
            kind: "missing_manifest",
            backup_id: "backup-2",
            operation_id: null,
            path: "backups/sample/backup-2",
            message: "The other backup manifest is missing.",
            proposed_action: "Review the affected entry.",
          },
        ]}
        restore={vi.fn()}
        remove={vi.fn()}
      />,
    );
    expect(html).toContain("Available backups remain listed. Review a backup before restoring it.");
    const actionButtons = Array.from(html.matchAll(/<button[^>]*>/gu), ([opening]) => opening);
    expect(actionButtons).toHaveLength(2);
    for (const opening of actionButtons) expect(opening).not.toContain('disabled=""');
  });

  it.each([
    [
      "recovery_required",
      "Available backups remain listed, but restoring requires recovery to finish.",
    ],
    [
      "unsafe_data",
      "Available backups remain listed. Review the current restore availability below.",
    ],
  ] as const)(
    "does not call degraded backups usable when restore is held by %s",
    (reason, message) => {
      const html = renderToStaticMarkup(
        <BackupHistory
          backups={[
            {
              id: "backup-1",
              port_id: port.id,
              path: "backups/sample/backup-1",
              created_at: 1,
              file_count: 1,
              size: 1024,
              sha256: "a".repeat(64),
            },
          ]}
          state="degraded"
          restoreAssessment={{ action: "backup_restore", availability: "held", reason }}
          restore={vi.fn()}
          remove={vi.fn()}
        />,
      );
      expect(html).toContain(message);
      expect(html).not.toContain("listed and usable");
      expect(html).toMatch(/<button[^>]*disabled=""[^>]*>[^]*?Restore/u);
      // A restore assessment does not establish a delete hold.
      expect(html).not.toContain("restoring and deleting require recovery");
    },
  );

  it.each(["idle", "pending", "failed"] as const)(
    "keeps a retained restore hold provisional while read state is %s",
    (status) => {
      const html = renderToStaticMarkup(
        <BackupHistory
          backups={[
            {
              id: "backup-1",
              port_id: port.id,
              path: "backups/sample/backup-1",
              created_at: 1,
              file_count: 1,
              size: 1024,
              sha256: "a".repeat(64),
            },
          ]}
          state="degraded"
          readState={{ status, hasInventory: true }}
          restoreAssessment={{
            action: "backup_restore",
            availability: "held",
            reason: "recovery_required",
          }}
          restore={vi.fn()}
          remove={vi.fn()}
        />,
      );
      expect(html).toContain(
        "Available backups remain listed. Review the current restore availability below.",
      );
      expect(html).not.toContain("restoring requires recovery to finish");
      expect(html).not.toContain("listed and usable");
    },
  );

  it("names unusable backups honestly and shows each recovery action outside technical details", () => {
    const html = renderToStaticMarkup(
      <BackupHistory
        backups={[]}
        state="degraded"
        problems={[
          {
            kind: "missing_manifest",
            backup_id: "backup-1",
            operation_id: null,
            path: "backups/sample/backup-1",
            message: "The manifest is missing.",
            proposed_action: "Review this entry before removing it.",
          },
          {
            kind: "unreadable_manifest",
            backup_id: "backup-2",
            operation_id: null,
            path: "backups/sample/backup-2",
            message: "The manifest cannot be read.",
            proposed_action: "Restore access, then check again.",
          },
        ]}
        restore={vi.fn()}
        remove={vi.fn()}
      />,
    );
    expect(html).toContain("Backups need attention");
    expect(html).toContain(
      "No backup is currently available to restore. Review the problems below.",
    );
    expect(html).not.toContain("No backups yet");
    expect(html).not.toContain("Restore</button>");
    expect(html.indexOf("What to do next")).toBeLessThan(html.indexOf("<details"));
    expect(html.indexOf("Review this entry before removing it.")).toBeLessThan(
      html.indexOf("<details"),
    );
    expect(html.indexOf("Restore access, then check again.")).toBeLessThan(
      html.indexOf("<details"),
    );
    expect(html.indexOf("backups/sample/backup-1")).toBeGreaterThan(html.indexOf("<details"));
    expect(html.indexOf("The manifest is missing.")).toBeGreaterThan(html.indexOf("<details"));
  });
});

it.each(["idle", "pending", "failed"] as const)(
  "keeps an unread %s list distinct from a current empty inventory",
  (status) => {
    const html = renderToStaticMarkup(
      <BackupHistory
        backups={[]}
        readState={{ status, hasInventory: false }}
        restore={vi.fn()}
        remove={vi.fn()}
      />,
    );
    expect(html).not.toContain("No backups yet");
    expect(html).toContain(status === "pending" ? "Loading backup" : "Backup history unavailable");
  },
);

it.each(["pending", "failed"] as const)(
  "discloses a last-loaded empty list during a %s refresh",
  (status) => {
    const html = renderToStaticMarkup(
      <BackupHistory
        backups={[]}
        readState={{ status, hasInventory: true }}
        restore={vi.fn()}
        remove={vi.fn()}
      />,
    );
    expect(html).toContain("Last-loaded backup list is empty");
    expect(html).toContain("last loaded backup list");
    expect(html).not.toContain("No backups yet");
  },
);

it("keeps a read failure's private diagnostics behind technical details without asserting a mutation outcome", () => {
  const failure = failureReport().presentation;
  failure.technical_message = "private/read/path: detailed failure";
  failure.technical_context = { path: "private/read/path" };
  const html = renderToStaticMarkup(
    <BackupHistory
      backups={[]}
      readState={{ status: "failed", hasInventory: false, failure }}
      retryRead={vi.fn()}
      restore={vi.fn()}
      remove={vi.fn()}
    />,
  );
  const primary = html.slice(0, html.indexOf("<details"));
  expect(primary).toContain("The backup list is unknown");
  expect(primary).not.toContain("private/read/path");
  expect(primary).not.toContain("whether anything changed");
  expect(primary).not.toContain("No files were changed");
  expect(primary).not.toContain("The change was saved");
  expect(html).toContain("private/read/path");
  expect(html).toContain("View technical details");
});

it("labels automatic snapshots with their version change and leaves manual ones unlabelled", () => {
  const base = {
    port_id: port.id,
    path: "backups/sample/x",
    created_at: 1,
    file_count: 1,
    size: 1024,
    sha256: "b".repeat(64),
  };
  const backups = [
    { ...base, id: "manual" },
    {
      ...base,
      id: "rollback",
      automatic: { operation: "rollback" as const, from_version: "2.0", to_version: "1.9" },
    },
    {
      ...base,
      id: "update",
      automatic: { operation: "update" as const, from_version: null, to_version: "3.0" },
    },
  ];
  const html = renderToStaticMarkup(
    <BackupHistory backups={backups} restore={vi.fn()} remove={vi.fn()} />,
  );
  expect(html).toContain("Automatic snapshot before restoring a previous version (2.0 to 1.9)");
  expect(html).toContain("Automatic snapshot before an update (to 3.0)");
  expect(html.match(/data-automatic-snapshot/gu)).toHaveLength(2);
  const manualRow = html.slice(
    html.indexOf('data-backup-id="manual"'),
    html.indexOf('data-backup-id="rollback"'),
  );
  expect(manualRow).not.toContain("Automatic snapshot");
});

it("builds one label per version change", () => {
  const label = (operation: "update" | "activation" | "rollback") =>
    automaticSnapshotLabel({ automatic: { operation, from_version: "1", to_version: "2" } });
  expect(label("update")).toBe("Automatic snapshot before an update (1 to 2)");
  expect(label("activation")).toBe("Automatic snapshot before activating a saved update (1 to 2)");
  expect(label("rollback")).toBe("Automatic snapshot before restoring a previous version (1 to 2)");
  expect(automaticSnapshotLabel({})).toBeUndefined();
});
