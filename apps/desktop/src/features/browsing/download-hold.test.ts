import { expect, it } from "vite-plus/test";
import { initializeLocalization } from "../../localization";
import { downloadHoldCopy, downloadHoldStatus, type DownloadHold } from "./DownloadHoldNotice";

const reasons: Record<DownloadHold["reason"], string> = {
  "bundled-game-data":
    "The packages include game data, and permission to download it isn’t confirmed.",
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
  "legacy-unclassified": "Downloads are paused while Portcove reviews them.",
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
    const copy = downloadHoldCopy(t, hold({ reason }), true);
    expect(copy.reason).toBe(expected);
    for (const sentence of [copy.lead, copy.reason, copy.next]) {
      expect(sentence).not.toContain(explanation);
      expect(sentence).toMatch(/^[A-Z].*\.$/u);
      // docs/CONTENT-DESIGN.md: explanations stay at 25 words or fewer per sentence.
      expect(words(sentence)).toBeLessThanOrEqual(25);
    }
  }
});

it("names the scope Core reported and the route that still works", () => {
  const t = initializeLocalization(["en-US"]).getFixedT(null, "installation");
  expect(downloadHoldCopy(t, hold(), true)).toEqual({
    lead: "Portcove can’t download this game.",
    reason: reasons["bundled-game-data"],
    next: "If you already have the game, choose Use an existing installation.",
  });
  // Without Core's attach-existing assessment the project's own route is named.
  expect(downloadHoldCopy(t, hold(), false).next).toBe(
    "Follow the project’s setup instructions to get the game.",
  );
  expect(downloadHoldCopy(t, hold({ extent: "platform" }), true).lead).toBe(
    "Portcove can’t download this game on this device.",
  );
  const scoped = [
    [
      "releases",
      "Portcove can’t download some releases of this game.",
      "You can still choose another release.",
    ],
    [
      "packages",
      "Portcove can’t download some files for this game.",
      "You can still choose another file.",
    ],
    [
      "reviewed-packages-only",
      "Portcove can download only reviewed files for this game.",
      "Choose one of the reviewed files.",
    ],
  ] as const;
  for (const [extent, lead, next] of scoped) {
    const copy = downloadHoldCopy(t, hold({ extent, offer_withheld: false }), true);
    expect(copy).toMatchObject({ lead, next });
    // A scoped hold never replaces the header status: the offer remains.
    expect(downloadHoldStatus(t, hold({ extent, offer_withheld: false }))).toBeUndefined();
  }
  expect(downloadHoldStatus(t, hold())).toBe("Portcove can’t download this game");
  expect(downloadHoldStatus(t, hold({ extent: "platform" }))).toBe(
    "Portcove can’t download this game on this device",
  );
});

it("translates the hold copy with the engineering locale", async () => {
  const localization = initializeLocalization(["en-US"]);
  try {
    await localization.changeLanguage("ar-XB");
    const arabic = localization.getFixedT(null, "installation");
    expect(downloadHoldCopy(arabic, hold(), true).lead).toBe("لا يستطيع Portcove تنزيل هذه اللعبة.");
  } finally {
    await localization.changeLanguage("en");
  }
});
