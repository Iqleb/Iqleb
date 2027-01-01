import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import { Palette } from "./Palette";
import type { PaletteItem } from "./items";

HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
  this.setAttribute("open", "");
};

const SENTENCE = "Commands and options apply to the open file.";
const items: PaletteItem[] = [
  { id: "command-help", group: "commands", label: "Help", icon: "help", run: vi.fn() },
  { id: "option-theme", group: "options", label: "Theme", icon: "adjustments-horizontal", value: "dark", values: [{ value: "dark", label: "Dark" }], onValue: vi.fn() },
];

const show = (fileOpen: boolean) =>
  render(
    <I18nContext.Provider value={makeTranslator("en")}>
      <Palette items={items} fileOpen={fileOpen} onClose={vi.fn()} />
    </I18nContext.Provider>,
  );
const field = () => screen.getByRole("combobox");
const described = () => document.getElementById(field().getAttribute("aria-describedby") ?? "")?.textContent;

afterEach(cleanup);

describe("the line at the foot of the search", () => {
  it("says what commands and options apply to while a file is open, also to a screen reader", () => {
    show(true);
    const foot = screen.getByText(SENTENCE);
    expect(screen.getByRole("listbox").compareDocumentPosition(foot) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(described()).toBe(SENTENCE);
  });

  it("is not there without an open file", () => {
    show(false);
    expect(screen.queryByText(SENTENCE)).toBeNull();
    expect(field().hasAttribute("aria-describedby")).toBe(false);
  });

  it("makes way for the values of an option, which are not about the file", () => {
    show(true);
    fireEvent.click(screen.getByRole("option", { name: "Theme" }));
    expect(screen.getByRole("listbox", { name: "Values of Theme" })).toBeTruthy();
    expect(screen.queryByText(SENTENCE)).toBeNull();
    expect(field().hasAttribute("aria-describedby")).toBe(false);
    fireEvent.keyDown(field(), { key: "Escape", code: "Escape" });
    expect(screen.getByText(SENTENCE)).toBeTruthy();
  });
});
