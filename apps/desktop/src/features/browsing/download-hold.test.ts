import { expect, it } from "vite-plus/test";
import { initializeLocalization } from "../../localization";
import type { PortListingStatus } from "../../types";
import { portStatus } from "../../test-fixtures";
import { catalogEntries } from "./catalog-entry";
import {
  downloadHoldCopy,
  downloadHoldRoute,
  downloadHoldStatus,
  type DownloadHold,
} from "./DownloadHoldNotice";

const reasons: Record<DownloadHold["reason"], string> = {
  "bundled-game-data":
    "The packages include original game files, and permission to download them isn’t confirmed.",
  "upstream-owned-route": "The project provides its own downloads and setup.",
  "package-facts-unresolved": "Portcove hasn’t confirmed the right package and its terms yet.",
  "legacy-rights-review": "Permission to download these packages is still under review.",
  "no-useful-route": "These packages don’t provide a usable copy of this game.",
  "upstream-prohibition": "The project’s terms restrict how these packages can be shared.",
  "safety-evidence-mismatch": "The project’s published safety check doesn’t match these packages.",
  "third-party-component-terms":
    "The packages include parts from other creators, and their terms aren’t confirmed.",
  "known-defective-artifact": "A known problem affects these packages.",
  "upstream-transition-unreviewed":
    "The project changed how it publishes packages, and Portcove hasn’t reviewed the change.",
  "legacy-unclassified": "The catalog doesn’t give a specific reason.",
};

const explanation =
  "Fresh bundled-package acquisition remains held for the documented mixed/uncertain game-data, music and soundfont permissions.";

function hold(change: Partial<DownloadHold> = {}): DownloadHold {
  return {
    extent: "listing",
    offer_withheld: true,
    reason: "bundled-game-data",
    explanation,
    tracking_issue: 2913,
    ...change,
  };
}

function words(sentence: string) {
  return sentence.split(/\s+/u).filter(Boolean).length;
}

it("explains every reason code Core can report in plain sentences, never the authored note", () => {
  const t = initializeLocalization(["en-US"]).getFixedT(null, "installation");
  for (const [reason, expected] of Object.entries(reasons) as [DownloadHold["reason"], string][]) {
    const copy = downloadHoldCopy(t, hold({ reason }), "existing");
    expect(copy.reason).toBe(expected);
    for (const sentence of [copy.lead, copy.reason, copy.next]) {
      expect(sentence).not.toContain(explanation);
      expect(sentence).toMatch(/^[A-Z].*\.$/u);
      // docs/CONTENT-DESIGN.md: explanations stay at 25 words or fewer per sentence.
      expect(words(sentence)).toBeLessThanOrEqual(25);
      // docs/CONTENT-DESIGN.md: one term for what is downloaded.
      expect(sentence).not.toMatch(/\bfiles? for\b|reviewed files|game data/u);
    }
  }
});

it("names the scope Core reported and the route that still works", () => {
  const t = initializeLocalization(["en-US"]).getFixedT(null, "installation");
  expect(downloadHoldCopy(t, hold(), "existing")).toEqual({
    lead: "Portcove can’t download this game.",
    reason: reasons["bundled-game-data"],
    next: "If you already have the game, choose Use an existing installation.",
  });
  // Without Core's attach-existing assessment, only routes that exist are named.
  expect(downloadHoldCopy(t, hold(), "setup-guide").next).toBe(
    "Follow the project’s setup guide to get the game.",
  );
  expect(downloadHoldCopy(t, hold(), "project-website").next).toBe(
    "Check the project’s website for other ways to get the game.",
  );
  // A registered player is never sent elsewhere for the game they have.
  for (const extent of ["listing", "platform", "releases"] as const)
    expect(downloadHoldCopy(t, hold({ extent }), "registered").next).toBe(
      "Your current installation stays as it is.",
    );
  expect(downloadHoldCopy(t, hold({ extent: "platform" }), "existing").lead).toBe(
    "Portcove can’t download this game on this device.",
  );
  // Core does not know whether an unheld release or package exists, so a
  // scoped hold states only its scope.
  const scoped = [
    [
      "releases",
      "Portcove can’t download some releases of this game.",
      "This doesn’t apply to the game’s other releases.",
    ],
    [
      "packages",
      "Portcove can’t download some packages for this game.",
      "This doesn’t apply to the game’s other packages.",
    ],
    [
      "reviewed-packages-only",
      "Portcove can download only reviewed packages for this game.",
      "This doesn’t apply to packages Portcove has reviewed.",
    ],
  ] as const;
  for (const [extent, lead, next] of scoped) {
    const copy = downloadHoldCopy(t, hold({ extent, offer_withheld: false }), "existing");
    expect(copy).toMatchObject({ lead, next });
    expect(copy.next).not.toMatch(/can still|choose/u);
    // A scoped hold never replaces the header status: the offer remains.
    expect(downloadHoldStatus(t, hold({ extent, offer_withheld: false }))).toBeUndefined();
  }
  expect(downloadHoldStatus(t, hold())).toBe("Portcove can’t download this game");
  expect(downloadHoldStatus(t, hold({ extent: "platform" }))).toBe(
    "Portcove can’t download this game on this device",
  );
});

it("chooses the route from Core's registration, attach assessment and listing guide", () => {
  const listing = {
    id: "held",
    name: "Held",
    summary: "A held game.",
    project_url: "https://github.com/example/held",
    platforms: [],
    availability: "unknown" as const,
  };
  const route = (actions: PortListingStatus["actions"], setupUrl?: string, registered = false) => {
    const status = {
      ...portStatus(),
      port_id: listing.id,
      ...(registered
        ? {
            external_runtime: {
              id: "runtime",
              port_id: listing.id,
              path: "/games/held",
              executable: "/games/held/game",
              version: "user-managed",
              platform: "linux-x86-64" as const,
              archive_sha256: "",
              immutable_tree_sha256: "",
              registered_at: 1,
              user_selected: { arguments: [] },
            },
          }
        : {}),
    };
    const [entry] = catalogEntries(
      undefined,
      {
        format_version: 1,
        listings: [{ ...listing, ...(setupUrl ? { setup_url: setupUrl } : {}) }],
      },
      [{ port_id: listing.id, status, actions }],
      [],
    );
    return downloadHoldRoute(entry!);
  };
  const attach = (allowed: boolean) => [{ action: "attach-existing" as const, allowed }];
  expect(route(attach(true))).toBe("existing");
  expect(route(attach(false), "https://example.com/setup")).toBe("setup-guide");
  expect(route(attach(false))).toBe("project-website");
  // Core refuses attach-existing for a registered listing; that is not a reason
  // to send the player elsewhere.
  expect(route(attach(false), undefined, true)).toBe("registered");
});

it("translates the hold copy with the engineering locale", async () => {
  const localization = initializeLocalization(["en-US"]);
  try {
    await localization.changeLanguage("ar-XB");
    const arabic = localization.getFixedT(null, "installation");
    expect(downloadHoldCopy(arabic, hold(), "existing").lead).toBe(
      "لا يستطيع Portcove تنزيل هذه اللعبة.",
    );
  } finally {
    await localization.changeLanguage("en");
  }
});
