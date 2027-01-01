import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(null) }));

import { makeTranslator } from "../i18n";
import { InspectShell } from "../testing/inspectShell";
import { PHASES, filePanel } from "../testing/stagePanels";

const t = makeTranslator("en");
const observers = new Set<() => void>();
const resize = () => observers.forEach((follow) => follow());

function overlaid(on: boolean) {
  document.getElementById("narrow")?.remove();
  if (!on) return;
  const style = document.head.appendChild(document.createElement("style"));
  style.id = "narrow";
  style.textContent = ".frame__body > .endpanel { position: absolute; }";
}

const REFUSED = { path: "/d/locked.xlsx", error: { kind: "read-failed", message: "in use", fields: { path: "/d/locked.xlsx" } }, keep: false };

function shell() {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(readonly follow: () => void) {}
      observe() {
        observers.add(this.follow);
      }
      disconnect() {
        observers.delete(this.follow);
      }
    },
  );
  const at = (notOpened: typeof REFUSED | null) => (
    <InspectShell phase={PHASES.ready} notOpened={notOpened}>
      {filePanel(PHASES.ready)}
    </InspectShell>
  );
  const { rerender } = render(at(null));
  return { refuse: () => rerender(at({ ...REFUSED })) };
}

const inspect = () => screen.getByRole("button", { name: t("inspect") });
const stage = () => document.querySelector<HTMLElement>(".frame__main")!;

afterEach(() => {
  cleanup();
  overlaid(false);
  vi.unstubAllGlobals();
});

describe("an end panel that lies over the stage takes the stage out of the Tab order", () => {
  it("makes the stage inert while Inspect covers it, and returns focus to Inspect on Close", () => {
    overlaid(true);
    shell();
    fireEvent.click(inspect());
    expect(stage().hasAttribute("inert")).toBe(true);
    const focus = vi.spyOn(inspect(), "focus").mockImplementation(() => {
      expect(stage().hasAttribute("inert")).toBe(false);
    });
    fireEvent.click(screen.getByRole("button", { name: t("inspectClose") }));
    expect(focus).toHaveBeenCalledOnce();
  });

  it("lifts the inert stage before Close hands focus back from Settings", () => {
    overlaid(true);
    shell();
    const gear = screen.getByRole("button", { name: t("settings") });
    fireEvent.click(gear);
    expect(stage().hasAttribute("inert")).toBe(true);
    const focus = vi.spyOn(gear, "focus").mockImplementation(() => {
      expect(stage().hasAttribute("inert")).toBe(false);
    });
    fireEvent.click(screen.getByRole("button", { name: t("settingsClose") }));
    expect(focus).toHaveBeenCalledOnce();
  });

  it.each([
    ["Settings", () => screen.getByRole("button", { name: t("settings") })],
    ["Help", () => screen.getByRole("button", { name: t("help") })],
    ["Inspect", inspect],
  ])("closes %s on a press beside it, focus going to its button, and not on one that began in it", (_, opener) => {
    overlaid(true);
    shell();
    fireEvent.click(opener());
    fireEvent.pointerDown(screen.getByRole("complementary"));
    fireEvent.click(document.querySelector(".frame__body")!);
    expect(screen.queryByRole("complementary")).toBeTruthy();
    fireEvent.pointerDown(document.querySelector(".frame__body")!);
    fireEvent.click(document.querySelector(".frame__body")!);
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(document.activeElement).toBe(opener());
  });

  it.each([
    ["Settings", () => screen.getByRole("button", { name: t("settings") })],
    ["Help", () => screen.getByRole("button", { name: t("help") })],
    ["Inspect", inspect],
  ])("closes %s when a dropped file can’t be opened, because the box that says so is on the stage", (_, opener) => {
    overlaid(true);
    const { refuse } = shell();
    fireEvent.click(opener());
    refuse();
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(stage().hasAttribute("inert")).toBe(false);
    fireEvent.click(opener());
    expect(screen.queryByRole("complementary")).toBeTruthy();
    refuse();
    expect(screen.queryByRole("complementary")).toBeNull();
  });

  it("stays open beside the stage when a dropped file can’t be opened, and when it comes to lie over that box", () => {
    const { refuse } = shell();
    fireEvent.click(inspect());
    refuse();
    expect(screen.queryByRole("complementary")).toBeTruthy();
    overlaid(true);
    act(() => resize());
    expect(stage().hasAttribute("inert")).toBe(true);
    expect(screen.queryByRole("complementary")).toBeTruthy();
  });

  it("closes before Adjust, left open under it, on Escape", () => {
    overlaid(true);
    shell();
    fireEvent.click(document.querySelector("button.planline")!);
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    const escape = () => fireEvent.keyDown(document.activeElement!, { key: "Escape", code: "Escape" });
    escape();
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(document.querySelector(".adjust")).toBeTruthy();
    escape();
    expect(document.querySelector(".adjust")).toBeNull();
  });

  it("keeps the stage inert when one panel replaces another", () => {
    overlaid(true);
    shell();
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    fireEvent.click(inspect());
    expect(document.querySelectorAll(".endpanel")).toHaveLength(1);
    expect(stage().hasAttribute("inert")).toBe(true);
  });

  it("follows the window across the overlay width", () => {
    shell();
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    expect(stage().hasAttribute("inert")).toBe(false);
    overlaid(true);
    resize();
    expect(stage().hasAttribute("inert")).toBe(true);
    overlaid(false);
    resize();
    expect(stage().hasAttribute("inert")).toBe(false);
  });

  it("gives focus to the panel when a narrower window puts it over the control in use", () => {
    shell();
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    inspect().focus();
    overlaid(true);
    act(() => resize());
    expect(stage().hasAttribute("inert")).toBe(true);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("settingsClose") }));
  });

  it("leaves the stage reachable while the panel sits beside it, and stays open on a press between the two", () => {
    shell();
    fireEvent.click(inspect());
    expect(stage().hasAttribute("inert")).toBe(false);
    fireEvent.click(document.querySelector(".frame__body")!);
    expect(screen.queryByRole("complementary")).toBeTruthy();
  });
});
