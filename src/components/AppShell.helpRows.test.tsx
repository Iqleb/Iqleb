import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(null) }));

import { makeTranslator, type TKey } from "../i18n";
import { InspectShell } from "../testing/inspectShell";
import { PHASES } from "../testing/stagePanels";

HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
  this.setAttribute("open", "");
};

const t = makeTranslator("en");
const setOpen = vi.fn();

function openFromHelp(title: TKey) {
  render(<InspectShell phase={PHASES.ready} terminal={{ lines: [], open: false, setOpen }} />);
  fireEvent.click(screen.getByRole("button", { name: t("help") }));
  const row = within(screen.getByRole("navigation", { name: t("helpPlaces") })).getByRole("button", { name: new RegExp(`^${t(title)}`) });
  row.focus();
  fireEvent.click(row);
  return row;
}

const help = () => screen.queryByRole("complementary", { name: t("helpTitle") });

afterEach(cleanup);

describe("a row of Help", () => {
  it("opens the search over Help and takes the focus back when the search closes", () => {
    const row = openFromHelp("helpSearchTitle");
    fireEvent.keyDown(within(screen.getByRole("dialog", { name: t("search") })).getByRole("combobox"), { key: "Escape", code: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(help()).toBeTruthy();
    expect(document.activeElement).toBe(row);
  });

  it.each([
    ["helpKeysTitle", "settingsKeyboard"],
    ["aboutTitle", "aboutTitle"],
  ] as const)("puts the page of %s in the place of Help", (title, page) => {
    openFromHelp(title);
    expect(help()).toBeNull();
    expect(screen.getByRole("complementary", { name: t("settingsPage", { page: t(page) }) })).toBeTruthy();
  });

  it("closes Help to show the terminal, and leaves the focus on its item in the status line", () => {
    openFromHelp("terminal");
    expect(help()).toBeNull();
    expect(setOpen).toHaveBeenCalledExactlyOnceWith(true);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("terminal") }));
  });
});
