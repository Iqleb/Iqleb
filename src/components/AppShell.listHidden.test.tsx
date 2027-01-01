import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { makeTranslator } from "../i18n";
import { runRows } from "../sessions/runRows";
import { InspectShell } from "../testing/inspectShell";
import { historyEntry } from "../testing/sessionFixtures";
import { PHASES, filePanel } from "../testing/stagePanels";

const t = makeTranslator("en");
const wide = window.innerWidth;
const PAST = runRows([], "", [historyEntry({ id: "later", finishedAt: 2 }), historyEntry({ id: "earlier", name: "clients.csv", finishedAt: 1 })], "json");

function Shell() {
  const [open, setOpen] = useState(true);
  return (
    <InspectShell
      phase={PHASES.ready}
      runs={{ rows: PAST, openId: "new", now: 0, open, onToggle: () => setOpen(!open), onSelect: () => {}, onClear: () => Promise.resolve(null) }}
    >
      {filePanel(PHASES.ready)}
    </InspectShell>
  );
}

function show(width: number) {
  window.innerWidth = width;
  render(<Shell />);
}

const button = (name: string) => screen.getByRole("button", { name });
const conversions = () => button(t("conversions"));
const pressed = () => conversions().getAttribute("aria-pressed");
const list = () => screen.queryByRole("navigation", { name: t("conversions") });
const panel = () => screen.queryByRole("complementary");
const search = (words: string | RegExp) => {
  fireEvent.keyDown(document.body, { key: "k", code: "KeyK", ctrlKey: true });
  return screen.queryByRole("option", { name: words });
};

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function open(this: HTMLDialogElement) {
    this.setAttribute("open", "");
  };
});

afterEach(() => {
  cleanup();
  window.innerWidth = wide;
});

describe("the Conversions button while an end panel takes the list's place", () => {
  it.each([["settings"], ["help"]] as const)("is not pressed, removes the list from the DOM, and one press closes %s and restores the list", (name) => {
    show(1000);
    expect(pressed()).toBe("true");
    expect(list()).toBeTruthy();
    fireEvent.click(button(t(name)));
    expect(pressed()).toBe("false");
    expect(list()).toBeNull();
    fireEvent.click(conversions());
    expect(panel()).toBeNull();
    expect(list()).toBeTruthy();
    expect(pressed()).toBe("true");
  });

  it("restores the list when the end panel closes on Escape", () => {
    show(1000);
    fireEvent.click(button(t("settings")));
    expect(list()).toBeNull();
    expect(pressed()).toBe("false");
    fireEvent.keyDown(document.activeElement!, { key: "Escape", code: "Escape" });
    expect(panel()).toBeNull();
    expect(list()).toBeTruthy();
    expect(pressed()).toBe("true");
  });

  it("closes an open end panel when a conversion is chosen from search", () => {
    show(1000);
    fireEvent.click(button(t("settings")));
    expect(panel()).toBeTruthy();
    const rowOption = search(/clients\.csv/);
    expect(rowOption).toBeTruthy();
    fireEvent.click(rowOption!);
    expect(panel()).toBeNull();
  });

  it("shows a list that was closed in one press too", () => {
    show(1000);
    fireEvent.click(conversions());
    expect(list()).toBeNull();
    fireEvent.click(button(t("settings")));
    fireEvent.click(conversions());
    expect(panel()).toBeNull();
    expect(list()).toBeTruthy();
    expect(pressed()).toBe("true");
  });

  it("gives focus to the button of the panel its shortcut closes", () => {
    show(1000);
    fireEvent.click(button(t("settings")));
    expect(panel()!.contains(document.activeElement)).toBe(true);
    fireEvent.keyDown(document.activeElement!, { key: "b", code: "KeyB", ctrlKey: true });
    expect(panel()).toBeNull();
    expect(document.activeElement).toBe(button(t("settings")));
  });

  it("has the search offer to show the list, not to hide it", () => {
    show(1000);
    fireEvent.click(button(t("settings")));
    expect(search(t("paletteShowConversions"))).toBeTruthy();
    expect(screen.queryByRole("option", { name: t("paletteHideConversions") })).toBeNull();
  });
});

describe("the Conversions button beside an end panel that leaves the list on screen", () => {
  it("stays pressed, and a press hides the list and keeps the panel", () => {
    show(1280);
    fireEvent.click(button(t("settings")));
    expect(pressed()).toBe("true");
    fireEvent.click(conversions());
    expect(list()).toBeNull();
    expect(panel()).toBeTruthy();
    expect(pressed()).toBe("false");
  });
});
