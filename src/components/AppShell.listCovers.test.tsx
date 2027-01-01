import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { makeTranslator } from "../i18n";
import { runRows } from "../sessions/runRows";
import type { Phase } from "../state";
import { folderPlan, handlers, ready } from "../testing/folderPlan";
import { InspectShell } from "../testing/inspectShell";
import { historyEntry } from "../testing/sessionFixtures";
import { PHASES, filePanel, pastPanel } from "../testing/stagePanels";

const t = makeTranslator("en");
const LATER = historyEntry({ id: "later", finishedAt: 2 });
const EARLIER = historyEntry({ id: "earlier", name: "clients.csv", finishedAt: 1 });
const focus = HTMLElement.prototype.focus;
const cancel = vi.fn();
const chosen = vi.fn();
const covered = () => document.querySelector(".frame__main")!.hasAttribute("inert");
const choose = (what: string) => () => chosen(what, covered());
const types = { hand: [], guessed: null, onColumn: vi.fn(), onAll: choose("types"), onGuess: vi.fn() };
const observers = new Set<() => void>();
const resize = () => observers.forEach((follow) => follow());

function overlaid(on: boolean) {
  document.getElementById("narrow")?.remove();
  if (!on) return;
  const style = document.head.appendChild(document.createElement("style"));
  style.id = "narrow";
  style.textContent =
    ".frame__body > :is(.runlist, .endpanel) { position: absolute; } .frame__body:has(> .endpanel) > .runlist { display: none; }";
}

const REFUSED = { path: "/d/locked.xlsx", error: { kind: "read-failed", message: "in use", fields: { path: "/d/locked.xlsx" } }, keep: false };

function Shell({ start, notOpened = null }: { start: Phase; notOpened?: typeof REFUSED | null }) {
  const [phase, setPhase] = useState(start);
  const [open, setOpen] = useState(false);
  const shown = phase.name === "past" ? phase.entry.id : null;
  const rows = runRows([], "", [LATER, EARLIER], "json").map((row) => ({ ...row, selected: row.id === shown }));
  return (
    <InspectShell
      phase={phase}
      notOpened={notOpened}
      formats={{ offered: ["parquet", "json"], onChoose: choose("format") }}
      onNew={() => setPhase({ name: "idle" })}
      onOpen={() => setPhase(PHASES.ready)}
      runs={{
        rows,
        openId: shown ?? "new",
        now: 0,
        open,
        onToggle: () => setOpen(!open),
        onSelect: (row) => row.entry && setPhase({ name: "past", entry: row.entry }),
        onClear: () => Promise.resolve(null),
      }}
    >
      {phase.name === "past" && pastPanel(phase.entry)}
      {(phase.name === "ready" || phase.name === "converting") && filePanel(phase, {}, { onCancel: cancel, types })}
      {phase.name === "plan" && folderPlan(phase, { ...handlers(), onConvert: choose("convert") })}
    </InspectShell>
  );
}

const show = (start: Phase = { name: "past", entry: LATER }) => render(<Shell start={start} />);
const button = (name: string) => screen.getByRole("button", { name });
const conversions = () => button(t("conversions"));
const list = () => document.querySelector<HTMLElement>("nav.runlist");
const row = (id: string) => document.querySelector<HTMLElement>(`[data-run="${id}"]`)!;
const press = (init: KeyboardEventInit) => fireEvent.keyDown(document.activeElement ?? document.body, init);
const escape = () => press({ key: "Escape", code: "Escape" });
const toggleList = () => press({ key: "b", code: "KeyB", ctrlKey: true });

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function open(this: HTMLDialogElement) {
    this.setAttribute("open", "");
  };
  HTMLElement.prototype.focus = function focusUnlessInert(this: HTMLElement, options?: FocusOptions) {
    if (!this.closest("[inert]")) focus.call(this, options);
  };
});

afterAll(() => {
  HTMLElement.prototype.focus = focus;
});

beforeEach(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      follow: () => void;
      constructor(callback: () => void) {
        this.follow = callback;
      }
      observe() {
        observers.add(this.follow);
      }
      disconnect() {
        observers.delete(this.follow);
      }
    },
  );
});

afterEach(() => {
  cleanup();
  overlaid(false);
  vi.unstubAllGlobals();
  cancel.mockReset();
  chosen.mockReset();
});

describe("a Conversions list that lies over the stage", () => {
  it("takes the stage out of the Tab order until it closes, and leaves the top bar in it", () => {
    overlaid(true);
    show();
    expect(covered()).toBe(false);
    fireEvent.click(conversions());
    expect(covered()).toBe(true);
    expect(list()!.hasAttribute("inert")).toBe(false);
    expect(conversions().closest("[inert]")).toBeNull();
    fireEvent.click(conversions());
    expect(list()).toBeNull();
    expect(covered()).toBe(false);
  });

  it.each([
    ["a row", () => row("earlier")],
    ["the top bar", () => button(t("help"))],
  ])("closes on Escape with focus on %s, focus going to the Conversions button", (_, held) => {
    overlaid(true);
    show();
    fireEvent.click(conversions());
    held().focus();
    escape();
    expect(list()).toBeNull();
    expect(covered()).toBe(false);
    expect(document.activeElement).toBe(conversions());
  });

  it("takes one Escape before the next one cancels a conversion", () => {
    overlaid(true);
    show(PHASES.converting);
    fireEvent.click(conversions());
    escape();
    expect(list()).toBeNull();
    expect(cancel).not.toHaveBeenCalled();
    escape();
    expect(cancel).toHaveBeenCalledOnce();
  });

  it.each([
    ["Adjust", "button.planline", ".adjust"],
    ["More", ".filehead__more", "[role=menu]"],
    ["the target list", ".targetlist__button", "[role=listbox]"],
  ])("takes one Escape before the next one closes %s, left open under it", (_, opener, popup) => {
    overlaid(true);
    show(PHASES.ready);
    const button = document.querySelector<HTMLElement>(opener)!;
    fireEvent.click(button);
    expect(document.querySelector(popup)).toBeTruthy();
    toggleList();
    expect(covered()).toBe(true);
    escape();
    expect(list()).toBeNull();
    expect(document.activeElement).toBe(conversions());
    expect(document.querySelector(popup)).toBeTruthy();
    escape();
    expect(document.querySelector(popup)).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it("closes when a conversion is chosen in it, focus going to the stage", () => {
    overlaid(true);
    show();
    fireEvent.click(conversions());
    row("earlier").focus();
    fireEvent.click(row("earlier"));
    expect(list()).toBeNull();
    expect(covered()).toBe(false);
    expect(document.activeElement).toBe(document.querySelector(".filename"));
    expect(document.activeElement!.textContent).toContain("clients");
  });

  it("closes when a conversion is chosen in the search, focus going to the stage", () => {
    overlaid(true);
    show();
    fireEvent.click(conversions());
    row("later").focus();
    press({ key: "k", code: "KeyK", ctrlKey: true });
    fireEvent.click(screen.getByRole("option", { name: /clients/ }));
    expect(list()).toBeNull();
    expect(document.activeElement).toBe(document.querySelector(".filename"));
    expect(document.activeElement!.textContent).toContain("clients");
  });

  it("closes before a setting is chosen in the search, focus going to the setting", () => {
    overlaid(true);
    show(PHASES.ready);
    fireEvent.click(conversions());
    row("later").focus();
    press({ key: "k", code: "KeyK", ctrlKey: true });
    fireEvent.click(screen.getByRole("option", { name: new RegExp(t("compression")) }));
    expect(list()).toBeNull();
    expect(document.activeElement?.closest('.adjust [data-setting="codec"]')).toBeTruthy();
  });

  it.each([
    ["a format", PHASES.ready, /^Convert to JSON/, () => expect(chosen.mock.calls).toEqual([["format", false]])],
    ["Adjust", PHASES.ready, /^Conversion settings/, () => expect(document.querySelector(".adjust")).toBeTruthy()],
    ["every column as text", PHASES.ready, /^Every column as text/, () => expect(chosen.mock.calls).toEqual([["types", false]])],
    ["Convert of a folder", ready(), /^Convert \d+ files/, () => expect(chosen.mock.calls).toEqual([["convert", false]])],
  ] as [string, Phase, RegExp, () => void][])("closes before %s is chosen in the search", (_, phase, name, happened) => {
    overlaid(true);
    show(phase);
    fireEvent.click(conversions());
    expect(covered()).toBe(true);
    row("later").focus();
    press({ key: "k", code: "KeyK", ctrlKey: true });
    fireEvent.click(screen.getByRole("option", { name }));
    expect(list()).toBeNull();
    happened();
  });

  it("closes when another file is shown under it, and stays open while Alt+Down steps through it", () => {
    overlaid(true);
    show();
    fireEvent.click(conversions());
    press({ key: "ArrowDown", code: "ArrowDown", altKey: true });
    expect(row("earlier").getAttribute("aria-current")).toBe("true");
    expect(covered()).toBe(true);
    press({ key: "o", code: "KeyO", ctrlKey: true });
    expect(list()).toBeNull();
    expect(covered()).toBe(false);
  });

  it.each([
    ["it lies open over the stage", () => {}],
    ["an end panel lies over both", () => fireEvent.click(button(t("settings")))],
  ])("closes when a dropped file can’t be opened while %s", (_, before) => {
    overlaid(true);
    const { rerender } = show();
    fireEvent.click(conversions());
    before();
    expect(covered()).toBe(true);
    rerender(<Shell start={{ name: "past", entry: LATER }} notOpened={REFUSED} />);
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(list()).toBeNull();
    expect(covered()).toBe(false);
  });

  it("closes on the way to the start screen, focus going to Open files", () => {
    overlaid(true);
    show();
    fireEvent.click(conversions());
    button(t("startScreenName")).focus();
    fireEvent.click(button(t("startScreenName")));
    expect(list()).toBeNull();
    expect(document.activeElement).toBe(button(t("startOpenFiles")));
  });

  it("closes when the conversion on screen is chosen again, focus going to the Conversions button", () => {
    overlaid(true);
    show();
    fireEvent.click(conversions());
    row("later").focus();
    fireEvent.click(row("later"));
    expect(list()).toBeNull();
    expect(document.activeElement).toBe(conversions());
  });

  it("closes on a click on the part of the stage it leaves in view", () => {
    overlaid(true);
    show();
    fireEvent.click(conversions());
    fireEvent.click(document.querySelector(".frame__body")!);
    expect(list()).toBeNull();
    expect(document.activeElement).toBe(conversions());
  });

  it("stays open when a press begins on a row and ends beside it", () => {
    overlaid(true);
    show();
    fireEvent.click(conversions());
    fireEvent.pointerDown(row("later"));
    fireEvent.click(document.querySelector(".frame__body")!);
    expect(list()).toBeTruthy();
  });

  it("takes focus on its current row when it opens over the control that had it", () => {
    overlaid(true);
    show();
    button(t("more")).focus();
    toggleList();
    expect(document.activeElement).toBe(row("later"));
  });

  it("gives way to an end panel, which closes first", () => {
    overlaid(true);
    show();
    fireEvent.click(conversions());
    fireEvent.click(button(t("settings")));
    expect(covered()).toBe(true);
    expect(screen.getByRole("complementary").hasAttribute("inert")).toBe(false);
    escape();
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(document.activeElement).toBe(button(t("settings")));
    expect(list()).toBeTruthy();
    expect(covered()).toBe(true);
    escape();
    expect(list()).toBeNull();
    expect(covered()).toBe(false);
  });

  const byButton = () => fireEvent.click(button(t("inspect")));
  const bySearch = () => {
    press({ key: "k", code: "KeyK", ctrlKey: true });
    fireEvent.click(screen.getByRole("option", { name: new RegExp(`^${t("inspect")}`) }));
  };

  it.each([
    ["is opened from the search over it", true, bySearch],
    ["was opened beside it in a wider window", false, byButton],
  ])("takes focus on its current row when an Inspect panel closes that %s", (_, narrow, openInspect) => {
    overlaid(narrow);
    show(PHASES.ready);
    fireEvent.click(conversions());
    openInspect();
    expect(screen.getByRole("complementary")).toBeTruthy();
    overlaid(true);
    act(resize);
    escape();
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(covered()).toBe(true);
    expect(list()!.contains(document.activeElement)).toBe(true);
    expect((document.activeElement as HTMLElement).tabIndex).toBe(0);
    escape();
    expect(list()).toBeNull();
    expect(document.activeElement).toBe(conversions());
  });

  it("follows the window across the overlay width and takes focus from the stage it comes to cover", () => {
    show();
    fireEvent.click(conversions());
    button(t("more")).focus();
    expect(covered()).toBe(false);
    overlaid(true);
    act(resize);
    expect(covered()).toBe(true);
    expect(document.activeElement).toBe(row("later"));
    overlaid(false);
    act(resize);
    expect(covered()).toBe(false);
  });
});

describe("an Inspect panel that lies over the stage", () => {
  it("gives focus to Open files when a new conversion takes it away", () => {
    overlaid(true);
    show(PHASES.ready);
    fireEvent.click(button(t("inspect")));
    expect(covered()).toBe(true);
    expect(document.activeElement!.closest(".endpanel")).toBeTruthy();
    press({ key: "n", code: "KeyN", ctrlKey: true });
    expect(covered()).toBe(false);
    expect(document.activeElement).toBe(button(t("startOpenFiles")));
  });
});

describe("a Conversions list beside the stage", () => {
  it("leaves the stage in the Tab order and stays open on Escape, a choice and a click between the islands", () => {
    show();
    fireEvent.click(conversions());
    expect(covered()).toBe(false);
    fireEvent.click(row("earlier"));
    escape();
    fireEvent.click(document.querySelector(".frame__body")!);
    expect(list()).toBeTruthy();
    expect(row("earlier").getAttribute("aria-current")).toBe("true");
  });
});
