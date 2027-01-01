import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(null) }));

import { makeTranslator } from "../../i18n";
import { InspectShell } from "../../testing/inspectShell";
import { inspection } from "../../testing/inspection";
import { PHASES, filePanel } from "../../testing/stagePanels";

const t = makeTranslator("en");

afterEach(cleanup);

const button = () => screen.getByRole("button", { name: t("inspect") });
const panel = () => screen.queryByRole("complementary", { name: t("inspector") });
const escape = () => fireEvent.keyDown(document.activeElement ?? window, { key: "Escape", code: "Escape" });

function show(phase: (typeof PHASES)[keyof typeof PHASES] = PHASES.ready, over: Parameters<typeof filePanel>[2] = {}) {
  return render(<InspectShell phase={phase}>{filePanel(phase, {}, over)}</InspectShell>);
}

describe("the Inspect panel", () => {
  it("opens from the button as the panel region with Settings first and selected, and the button says it is pressed", () => {
    show();
    expect(button().getAttribute("aria-pressed")).toBe("false");
    expect(button().getAttribute("aria-description")).toBe(t("inspectTitle"));
    expect(panel()).toBeNull();
    fireEvent.click(button());
    expect(button().getAttribute("aria-pressed")).toBe("true");
    expect(panel()!.getAttribute("data-region")).toBe("panel");
    expect(panel()!.parentElement!.lastElementChild).toBe(panel());
    const tabs = within(panel()!).getAllByRole("tab");
    expect(tabs.map((tab) => tab.textContent)).toEqual([t("settings"), t("inspectChanges"), t("inspectFile")]);
    expect(tabs[0].getAttribute("aria-selected")).toBe("true");
    expect(within(panel()!).getByRole("tabpanel").getAttribute("data-inspect")).toBe("settings");
    expect(document.activeElement).toBe(tabs[0]);
    expect(within(panel()!).getByRole("tabpanel").getAttribute("aria-labelledby")).toBe(tabs[0].id);
  });

  it("closes from the button, and focus stays on it", () => {
    show();
    fireEvent.click(button());
    fireEvent.click(button());
    expect(panel()).toBeNull();
    expect(button().getAttribute("aria-pressed")).toBe("false");
    expect(document.activeElement).toBe(button());
  });

  it("closes from Close Inspect, which carries the fixed Escape binding, and gives focus back to the button", () => {
    show();
    fireEvent.click(button());
    const close = within(panel()!).getByRole("button", { name: t("inspectClose") });
    expect(close.getAttribute("data-action")).toBe("closePanel");
    expect(close.getAttribute("aria-keyshortcuts")).toBe("Escape");
    fireEvent.click(close);
    expect(panel()).toBeNull();
    expect(document.activeElement).toBe(button());
    expect(button().getAttribute("aria-pressed")).toBe("false");
  });

  it("closes on Escape and gives focus back to the button", () => {
    show();
    fireEvent.click(button());
    escape();
    expect(panel()).toBeNull();
    expect(document.activeElement).toBe(button());
  });

  it("moves between its tabs with the arrow keys", () => {
    show();
    fireEvent.click(button());
    fireEvent.keyDown(document.activeElement!, { key: "ArrowRight" });
    expect(document.activeElement).toBe(within(panel()!).getByRole("tab", { name: t("inspectChanges") }));
    fireEvent.keyDown(document.activeElement!, { key: "ArrowRight" });
    const file = within(panel()!).getByRole("tab", { name: t("inspectFile") });
    expect(file.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(file);
    expect(within(panel()!).getByRole("tabpanel").getAttribute("data-inspect")).toBe("file");
  });

  it("makes the body of a tab with no control a tab stop, and leaves one with controls alone", () => {
    const stop = (name: string) => {
      fireEvent.click(within(panel()!).getByRole("tab", { name }));
      return within(panel()!).getByRole("tabpanel").tabIndex;
    };
    show();
    fireEvent.click(button());
    expect([stop(t("settings")), stop(t("inspectChanges")), stop(t("inspectFile"))]).toEqual([-1, 0, 0]);
    cleanup();
    show({ ...PHASES.ready, info: inspection({ rowCount: 2, fileBytes: 2048, suggestedDelimiter: ";" }) });
    fireEvent.click(button());
    const changes = t("inspectChangesCount", { number: 1 });
    expect(stop(changes)).toBe(-1);
    expect(within(within(panel()!).getByRole("tabpanel")).getAllByRole("button").length).toBeGreaterThan(0);
  });

  it("keeps the tab that was shown when it is opened again for the same file", () => {
    show();
    fireEvent.click(button());
    fireEvent.click(within(panel()!).getByRole("tab", { name: t("inspectFile") }));
    escape();
    fireEvent.click(button());
    expect(within(panel()!).getByRole("tab", { name: t("inspectFile") }).getAttribute("aria-selected")).toBe("true");
  });
});

describe("Escape with Inspect open", () => {
  it("closes an open menu first, then Inspect, and only then cancels a running conversion", () => {
    const onCancel = vi.fn();
    show(PHASES.converting, { onCancel });
    fireEvent.click(button());
    fireEvent.click(screen.getByRole("button", { name: t("more") }));
    expect(screen.getByRole("menu")).toBeTruthy();
    escape();
    expect(screen.queryByRole("menu")).toBeNull();
    expect(panel()).toBeTruthy();
    expect(onCancel).not.toHaveBeenCalled();
    escape();
    expect(panel()).toBeNull();
    expect(document.activeElement).toBe(button());
    expect(onCancel).not.toHaveBeenCalled();
    escape();
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("closes the notices popover first and Inspect second", () => {
    const phase = { ...PHASES.ready, info: inspection({ rowCount: 2, fileBytes: 2048, suggestedDelimiter: ";" }) };
    show(phase);
    fireEvent.click(button());
    fireEvent.click(document.querySelector<HTMLElement>("button.ntoken")!);
    expect(screen.getByRole("dialog")).toBeTruthy();
    escape();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(panel()).toBeTruthy();
    escape();
    expect(panel()).toBeNull();
    expect(document.activeElement).toBe(button());
  });

  it.each([
    ["ready", undefined],
    ["failed", { kind: "disk-full", message: "No space left on device.", fields: {} }],
  ])("keeps the row of the bar, so it is neither faded in nor said again, when Inspect opens and closes on a %s file", (_, error) => {
    show(PHASES.ready, { error });
    const row = document.querySelector(".bar__row");
    fireEvent.click(button());
    expect(document.querySelector(".bar__row")).toBe(row);
    fireEvent.click(button());
    expect(document.querySelector(".bar__row")).toBe(row);
  });

  it("opening Inspect closes the target list that was open", () => {
    show();
    fireEvent.click(document.querySelector<HTMLElement>(".targetlist__button")!);
    expect(screen.getByRole("listbox")).toBeTruthy();
    fireEvent.click(button());
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("opening Inspect closes a notices popover that was open", () => {
    const phase = { ...PHASES.ready, info: inspection({ rowCount: 2, fileBytes: 2048, suggestedDelimiter: ";" }) };
    show(phase);
    fireEvent.click(document.querySelector<HTMLElement>("button.ntoken")!);
    expect(screen.getByRole("dialog")).toBeTruthy();
    fireEvent.click(button());
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(panel()).toBeTruthy();
  });
});
