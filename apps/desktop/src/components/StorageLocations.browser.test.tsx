import { captureParityState } from "../../test/parity-capture";
import { controlledAct as act } from "../../test/controlled-react-act";
import { render as renderComponent, cleanup, type RenderResult } from "vitest-browser-react";
import { useRef, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vite-plus/test";
import { userEvent } from "vite-plus/test/browser";
import { LibrarySelectionCard } from "./Chrome";
import { desktopApi } from "../api";
import { failureReport } from "../test-fixtures";
import {
  useLibrarySelectionLanding,
  useLibrarySelectionReturn,
} from "../features/app-shell/use-library-selection-return";

let root: RenderResult;
let container: HTMLDivElement;

function RemountedWorkspace({
  generation,
  trigger,
  consume,
  switchLibrary,
  resetLibrary,
}: {
  generation: number;
  trigger?: "switch" | "reset" | undefined;
  consume: () => void;
  switchLibrary: (path: string) => Promise<void>;
  resetLibrary: () => Promise<void>;
}) {
  const workspace = useRef<HTMLElement>(null);
  useLibrarySelectionLanding(trigger, workspace, consume);
  return (
    <main ref={workspace} data-focus-region="workspace" tabIndex={-1}>
      <LibrarySelectionCard
        selection={{
          root: generation === 1 ? "E:/Portcove" : "F:/Other Portcove",
          source: "saved",
        }}
        choose={async () => "F:/Other Portcove"}
        switchLibrary={switchLibrary}
        reset={resetLibrary}
      />
    </main>
  );
}

function RemountFixture({ noOp = false }: { noOp?: boolean } = {}) {
  const [generation, setGeneration] = useState(1);
  const { switchFromSettings, resetFromSettings, returnToSelection, consume } =
    useLibrarySelectionReturn(
      generation,
      async (_path, accepted) => {
        const destination = noOp ? generation : generation + 1;
        setGeneration(destination);
        accepted(destination);
      },
      async (accepted) => {
        const destination = generation + 1;
        setGeneration(destination);
        accepted(destination);
      },
    );
  return (
    <>
      {noOp && (
        <button onClick={() => setGeneration((current) => current + 1)}>Refresh workspace</button>
      )}
      <RemountedWorkspace
        key={generation}
        generation={generation}
        trigger={returnToSelection}
        consume={consume}
        switchLibrary={switchFromSettings}
        resetLibrary={resetFromSettings}
      />
    </>
  );
}

function button(label: string) {
  const match = [...document.body.querySelectorAll("button")].find((candidate) =>
    candidate.textContent?.includes(label),
  );
  if (!(match instanceof HTMLButtonElement)) throw new Error(`missing button: ${label}`);
  return match;
}

async function click(label: string) {
  await act(async () => {
    button(label).click();
  });
}

beforeEach(async () => {
  vi.spyOn(desktopApi, "defaultLibraryRoot").mockResolvedValue("C:/Users/test/Portcove");
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => {
    callback(0);
    return 1;
  });
  Object.defineProperty(HTMLElement.prototype, "scrollIntoView", {
    configurable: true,
    value: vi.fn(),
  });
  container = document.createElement("div");
  document.body.append(container);
  root = await renderComponent(null, { container: document.body.appendChild(container) });
});

afterEach(async () => {
  await cleanup();
  container.remove();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("Storage locations", () => {
  it("hands focus to the new workspace after a real generation-key remount", async () => {
    await root.rerender(<RemountFixture />);
    const oldSwitchTrigger = button("Choose another library");
    await click("Choose another library");
    await click("Switch library");
    const newSwitchTrigger = button("Choose another library");
    expect(newSwitchTrigger).not.toBe(oldSwitchTrigger);
    expect(document.activeElement).toBe(newSwitchTrigger);
    expect(document.body.querySelector('[role="dialog"]')).toBeNull();

    const oldResetTrigger = button("Use default library");
    await click("Use default library");
    await click("Open default library");
    const newResetTrigger = button("Use default library");
    expect(newResetTrigger).not.toBe(oldResetTrigger);
    expect(document.activeElement).toBe(newResetTrigger);
  });

  it("does not transfer focus to a later workspace after a no-op selection", async () => {
    await root.rerender(<RemountFixture noOp />);
    const original = button("Choose another library");
    await click("Choose another library");
    await click("Switch library");
    expect(document.activeElement).toBe(original);
    const refresh = button("Refresh workspace");
    refresh.focus();
    await click("Refresh workspace");
    expect(button("Choose another library")).not.toBe(original);
    expect(document.activeElement).toBe(refresh);
  });

  it("reviews saving the current library when its selection only applies to this launch", async () => {
    const switchLibrary = vi.fn().mockResolvedValue(undefined);
    await root.rerender(
      <LibrarySelectionCard
        selection={{ root: "E:/Portcove", source: "invocation" }}
        choose={async () => "E:/Portcove"}
        switchLibrary={switchLibrary}
      />,
    );
    await click("Choose another library");
    expect(document.body.textContent).toContain("Save this library for startup?");
    expect(document.body.textContent).toContain("save it for future launches");
    expect(switchLibrary).not.toHaveBeenCalled();
    await click("Save startup choice");
    expect(switchLibrary).toHaveBeenCalledExactlyOnceWith("E:/Portcove");
  });

  it("keeps picker cancellation neutral and reviews a whole-library switch before applying it", async () => {
    const choose = vi.fn().mockResolvedValueOnce(null).mockResolvedValueOnce("F:/Other Portcove");
    const switchLibrary = vi.fn().mockResolvedValue(undefined);
    const reset = vi.fn().mockResolvedValue(undefined);
    await root.rerender(
      <LibrarySelectionCard
        selection={{ root: "E:/Portcove", source: "saved" }}
        choose={choose}
        switchLibrary={switchLibrary}
        reset={reset}
      />,
    );

    await click("Choose another library");
    expect(container.textContent).not.toContain("Switch libraries?");
    expect(switchLibrary).not.toHaveBeenCalled();

    const trigger = button("Choose another library");
    await click("Choose another library");
    expect(document.body.querySelector('[role="dialog"]')).not.toBeNull();
    expect(document.body.textContent).toContain("Switch libraries?");
    expect(document.body.textContent).toContain("F:/Other Portcove");
    expect(document.body.textContent).toContain(
      "The library you open uses its own game install folder settings",
    );
    expect(switchLibrary).not.toHaveBeenCalled();
    await expect.poll(() => document.activeElement).toBe(button("Keep current library"));
    await captureParityState("library-switch-review");
    await click("Keep current library");
    expect(document.activeElement).toBe(trigger);
    expect(document.body.querySelector('[role="dialog"]')).toBeNull();

    choose.mockResolvedValueOnce("F:/Other Portcove");
    await click("Choose another library");
    await click("Switch library");
    expect(switchLibrary).toHaveBeenCalledWith("F:/Other Portcove");
    expect(reset).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(trigger);
  });

  it("describes the canonical target and submits the exact reviewed choice only on confirmation", async () => {
    const switchLibrary = vi.fn().mockResolvedValue(undefined);
    const inspect = vi.fn().mockResolvedValue({
      path: "F:/Canonical Portcove",
      source: "saved",
      effect: "open",
      contents: "existing_database",
      resets_preferences: false,
      review_sha256: "reviewed-target",
    });
    await root.rerender(
      <LibrarySelectionCard
        selection={{ root: "E:/Portcove", source: "saved" }}
        choose={async () => "F:/Alias"}
        inspect={inspect}
        switchLibrary={switchLibrary}
      />,
    );

    await click("Choose another library");
    expect(inspect).toHaveBeenCalledExactlyOnceWith("F:/Alias");
    expect(document.body.textContent).toContain("F:/Canonical Portcove");
    expect(document.body.textContent).toContain("This folder contains a library database.");
    expect(switchLibrary).not.toHaveBeenCalled();
    await click("Switch library");
    expect(switchLibrary).toHaveBeenCalledExactlyOnceWith(
      "F:/Canonical Portcove",
      "reviewed-target",
    );
  });

  it("keeps focus and submits the reviewed library once while switching", async () => {
    let finishSwitch!: () => void;
    const pending = new Promise<void>((resolve) => {
      finishSwitch = resolve;
    });
    const switchLibrary = vi.fn(() => pending);
    await root.rerender(
      <LibrarySelectionCard
        selection={{ root: "E:/Portcove", source: "saved" }}
        choose={async () => "F:/Alias"}
        inspect={async () => ({
          path: "F:/Canonical Portcove",
          source: "saved",
          effect: "open",
          contents: "existing_database",
          resets_preferences: false,
          review_sha256: "reviewed-target",
        })}
        switchLibrary={switchLibrary}
      />,
    );
    const trigger = button("Choose another library");
    await click("Choose another library");
    const apply = button("Switch library");
    try {
      apply.focus();
      await userEvent.keyboard("{Enter}");
      await expect.poll(() => document.activeElement).toBe(apply);
      expect(apply.getAttribute("aria-busy")).toBe("true");
      await userEvent.keyboard("{Enter}{Space}{Escape}");
      expect(switchLibrary).toHaveBeenCalledExactlyOnceWith(
        "F:/Canonical Portcove",
        "reviewed-target",
      );
      expect(document.querySelector('[role="dialog"]')).not.toBeNull();
    } finally {
      await act(async () => finishSwitch());
    }
    await expect.poll(() => document.activeElement).toBe(trigger);
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });

  it("returns focus without a write when a picked alias is already the startup library", async () => {
    const switchLibrary = vi.fn();
    await root.rerender(
      <LibrarySelectionCard
        selection={{ root: "E:/Portcove", source: "saved" }}
        choose={async () => "F:/Alias"}
        inspect={async () => ({
          path: "E:/Portcove",
          source: "saved",
          effect: "keep",
          contents: "existing_database",
          resets_preferences: false,
          review_sha256: "same-target",
        })}
        switchLibrary={switchLibrary}
      />,
    );
    const trigger = button("Choose another library");

    await click("Choose another library");
    expect(document.body.textContent).toContain("This library is already selected");
    await click("Done");
    expect(switchLibrary).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(trigger);
  });

  it("uses a separately named review before selecting the platform default", async () => {
    const reset = vi.fn().mockResolvedValue(undefined);
    await root.rerender(
      <LibrarySelectionCard
        selection={{ root: "E:/Portcove", source: "saved" }}
        choose={vi.fn()}
        switchLibrary={vi.fn()}
        reset={reset}
      />,
    );

    await click("Use default library");
    expect(desktopApi.defaultLibraryRoot).toHaveBeenCalledTimes(1);
    expect(document.body.textContent).toContain("Open the default library?");
    expect(document.body.textContent).toContain("C:/Users/test/Portcove");
    expect(document.body.textContent).toContain(
      "Files in the current library will stay where they are",
    );
    expect(document.body.textContent).toContain(
      "The default library uses its own game install folder settings",
    );
    expect(document.body.textContent).toContain(
      "If host preferences are damaged or from a newer format",
    );
    expect(reset).not.toHaveBeenCalled();
    await captureParityState("library-default-review");
    await click("Open default library");
    expect(reset).toHaveBeenCalledTimes(1);
    expect(document.activeElement).toBe(button("Use default library"));
  });

  it("refuses default reset when the real destination cannot be resolved", async () => {
    vi.mocked(desktopApi.defaultLibraryRoot).mockRejectedValueOnce(
      new Error("Default location unavailable"),
    );
    const reset = vi.fn();
    await root.rerender(
      <LibrarySelectionCard
        selection={{ root: "E:/Portcove", source: "saved" }}
        choose={vi.fn()}
        switchLibrary={vi.fn()}
        reset={reset}
      />,
    );
    await click("Use default library");
    expect(document.body.querySelector('[role="dialog"]')).toBeNull();
    expect(document.body.textContent).toContain("Default location unavailable");
    await captureParityState("library-default-unresolved");
    expect(reset).not.toHaveBeenCalled();
  });

  it("dismisses a reset review with Escape and returns focus without changing selection", async () => {
    const reset = vi.fn();
    await root.rerender(
      <LibrarySelectionCard
        selection={{ root: "E:/Portcove", source: "saved" }}
        choose={vi.fn()}
        switchLibrary={vi.fn()}
        reset={reset}
      />,
    );
    const trigger = button("Use default library");
    await click("Use default library");
    await act(async () => {
      document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    });
    expect(document.body.querySelector('[role="dialog"]')).toBeNull();
    expect(document.activeElement).toBe(trigger);
    expect(reset).not.toHaveBeenCalled();
  });

  it("retains structured refusal details and clears them before a new selection", async () => {
    const error = failureReport();
    error.code = "state";
    error.presentation.summary = "The current operation state could not be confirmed.";
    error.presentation.technical_message =
      "this library was created by a newer Portcove database schema";
    error.presentation.technical_context = { library_schema_version: "999" };
    const switchLibrary = vi.fn().mockRejectedValue(error);
    await root.rerender(
      <LibrarySelectionCard
        selection={{ root: "E:/Portcove", source: "saved" }}
        choose={vi.fn().mockResolvedValue("F:/Other Portcove")}
        switchLibrary={switchLibrary}
      />,
    );
    const trigger = button("Choose another library");
    await click("Choose another library");
    await click("Switch library");
    expect(document.activeElement).toBe(trigger);
    const alert = document.body.querySelector('[role="alert"]');
    expect(alert?.textContent).toContain(error.presentation.summary);
    expect(alert?.textContent).toContain(error.presentation.technical_message);
    expect(alert?.textContent).toContain("999");
    expect(alert?.textContent).toContain("couldn't confirm whether anything changed");
    expect(alert?.textContent).not.toContain("No files were changed");
    expect(alert?.querySelector("details")?.open).toBe(false);
    await captureParityState("library-switch-refusal");
    await act(async () => {
      alert?.querySelector("summary")?.click();
    });
    expect(alert?.querySelector("details")?.open).toBe(true);
    await captureParityState("library-switch-refusal-details");
    expect(switchLibrary).toHaveBeenCalledTimes(1);
    await click("Choose another library");
    expect(document.body.querySelector('[role="alert"]')).toBeNull();
    expect(switchLibrary).toHaveBeenCalledTimes(1);
  });

  it("keeps the review modal while switching and exposes failure before another review", async () => {
    let rejectSwitch!: (error: Error) => void;
    const switchLibrary = vi.fn().mockReturnValue(
      new Promise<void>((_resolve, reject) => {
        rejectSwitch = reject;
      }),
    );
    const choose = vi.fn().mockResolvedValue("F:/Other Portcove");
    await root.rerender(
      <LibrarySelectionCard
        selection={{ root: "E:/Portcove", source: "saved" }}
        choose={choose}
        switchLibrary={switchLibrary}
        reset={vi.fn()}
      />,
    );
    const trigger = button("Choose another library");
    await click("Choose another library");
    await click("Switch library");
    expect(button("Switching…").getAttribute("aria-disabled")).toBe("true");
    await captureParityState("library-switch-busy");
    await act(async () => {
      document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    });
    expect(document.body.querySelector('[role="dialog"]')).not.toBeNull();
    await act(async () => rejectSwitch(new Error("selected library is unavailable")));
    expect(document.body.querySelector('[role="dialog"]')).toBeNull();
    expect(document.body.textContent).toContain("selected library is unavailable");
    await captureParityState("library-switch-failed");
    expect(document.activeElement).toBe(trigger);
    expect(switchLibrary).toHaveBeenCalledTimes(1);
    await click("Choose another library");
    expect(choose).toHaveBeenCalledTimes(2);
    expect(switchLibrary).toHaveBeenCalledTimes(1);
  });
});
