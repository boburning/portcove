import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vite-plus/test";
import { DetailPendingChangesProvider } from "../../components/detail-pending-changes";
import type { PortStatus } from "../../types";
import type { Organization } from "../organization/OrganizationControls";
import type { CatalogEntry } from "./catalog-entry";
import { GameAlternatives, ImplementationFacts } from "./GameAlternatives";

const port = {
  id: "p",
  name: "Port",
  summary: "Summary",
  platforms: [],
  presentation: { source_requirements: [{ label: "Disc {{x}}" }] },
} as unknown as CatalogEntry;
const status = { active: { version: "1.2.3" } } as unknown as PortStatus;

it("translates implementation fact labels and keeps exact values verbatim", async () => {
  const { initializeLocalization } = await import("../../localization");
  const localization = initializeLocalization(["en-US"]);
  const facts = () => renderToStaticMarkup(<ImplementationFacts port={port} status={status} />);
  expect(facts()).toContain("Runs on: Not recorded");
  expect(facts()).toContain("Original files: <bdi>Disc {{x}}</bdi>");
  expect(facts()).toContain("Managed installation · <bdi>1.2.3</bdi>");
  try {
    await localization.changeLanguage("ar-XB");
    expect(facts()).toContain("يعمل على: غير مسجل");
    expect(facts()).toContain("الملفات الأصلية: <bdi>Disc {{x}}</bdi>");
    expect(facts()).toContain("تثبيت مُدار · <bdi>1.2.3</bdi>");
  } finally {
    await localization.changeLanguage("en");
  }
});

it("holds viewing another option while this page has unsaved changes", async () => {
  const { initializeLocalization } = await import("../../localization");
  initializeLocalization(["en-US"]);
  const other = { ...port, id: "q", name: "Other port" } as CatalogEntry;
  const render = (pending: number) =>
    renderToStaticMarkup(
      <DetailPendingChangesProvider value={pending}>
        <GameAlternatives
          port={port}
          ports={[port, other]}
          statuses={new Map()}
          organization={{} as Organization}
          onSelect={() => undefined}
        />
      </DetailPendingChangesProvider>,
    );
  const viewButtons = (markup: string) =>
    [...markup.matchAll(/<button[^>]*data-detail-origin="detail:alternative:(\w)"[^>]*>/g)].map(
      ([button, id]) => ({
        id,
        held: /\saria-disabled="true"/.test(button) && !/\sdisabled=""/.test(button),
        described: /\saria-describedby="/.test(button),
      }),
    );
  const idle = render(0);
  expect(idle).not.toContain("unsaved");
  expect(viewButtons(idle)).toEqual([
    { id: "p", held: false, described: false },
    { id: "q", held: false, described: false },
  ]);
  const pending = render(2);
  expect(pending).toContain(
    "Save or discard the 2 unsaved changes on this page before you view another option.",
  );
  const selector = (markup: string) => /<[^>]*role="combobox"[^>]*>/.exec(markup)?.[0] ?? "";
  expect(selector(idle)).toContain("combobox");
  expect(selector(idle)).not.toMatch(/\sdata-disabled|\sdisabled=""/);
  // The selector is held too, and its description states why.
  expect(selector(pending)).toMatch(/\sdata-disabled|\sdisabled=""/);
  // Only switching away is held; the notice explains the held control.
  expect(viewButtons(pending)).toEqual([
    { id: "p", held: false, described: false },
    { id: "q", held: true, described: true },
  ]);
});
