import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import { setPlatform } from "../../platform";
import { Palette } from "./Palette";
import type { PaletteItem } from "./items";

HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
  this.setAttribute("open", "");
};

const t = makeTranslator("en");
const onClose = vi.fn();
const ran = vi.fn();
const onTheme = vi.fn();

const THEMES = [
  { value: "system", label: "System" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];

function Host({ extra = [] }: { extra?: PaletteItem[] }) {
  const [theme, setTheme] = useState("system");
  const items: PaletteItem[] = [
    {
      id: "option-theme",
      group: "options",
      label: "Theme",
      hint: THEMES.find((entry) => entry.value === theme)?.label,
      icon: "adjustments-horizontal",
      value: theme,
      values: THEMES,
      onValue: (value) => {
        onTheme(value);
        setTheme(value);
      },
    },
    { id: "command-open", group: "commands", label: "Open files", icon: "file-import", run: () => ran("open") },
    { id: "format-json", group: "formats", label: "Convert to JSON", icon: "arrow-right", run: () => ran("json") },
    { id: "file-b", group: "files", label: "b.csv", hint: "Done", icon: "file", run: () => ran("b") },
    { id: "command-help", group: "commands", label: "Help", icon: "help", run: () => ran("help") },
    ...extra,
  ];
  return (
    <I18nContext.Provider value={t}>
      <Palette items={items} onClose={onClose} />
    </I18nContext.Provider>
  );
}

const input = () => screen.getByRole("combobox") as HTMLInputElement;
const options = () => screen.queryAllByRole("option");
const names = () => options().map((option) => option.querySelector("bdi")!.textContent);
const active = () => document.getElementById(input().getAttribute("aria-activedescendant") ?? "");
const key = (name: string) => fireEvent.keyDown(input(), { key: name, code: name });
const type = (value: string) => fireEvent.change(input(), { target: { value } });

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  setPlatform("windows");
});

describe("Palette", () => {
  it("names its row on Linux without the attribute that takes the focused state from the field there", () => {
    setPlatform("linux");
    render(<Host />);
    key("ArrowDown");
    expect(input().hasAttribute("aria-activedescendant")).toBe(false);
    expect(document.getElementById(input().dataset.currentRow!)).toBe(options()[1]);
    type("zzz");
    expect(input().dataset.currentRow).toBeUndefined();
  });

  it("is a modal dialog named Search with the field focused and a list it controls", () => {
    render(<Host />);
    const dialog = screen.getByRole("dialog", { name: "Search" });
    expect(dialog.hasAttribute("open")).toBe(true);
    expect(document.activeElement).toBe(input());
    expect(input().getAttribute("aria-label")).toBe("Search files, formats and commands");
    expect(input().getAttribute("aria-expanded")).toBe("true");
    const list = screen.getByRole("listbox", { name: "Results" });
    expect(input().getAttribute("aria-controls")).toBe(list.id);
    expect(dialog.querySelector("kbd, button")).toBeNull();
  });

  it("groups the results as Files, Formats, Commands, Options whatever order they come in", () => {
    render(<Host />);
    const groups = screen.getAllByRole("group");
    expect(groups.map((group) => group.getAttribute("aria-label"))).toEqual(["Files", "Formats", "Commands", "Options"]);
    expect(names()).toEqual(["b.csv", "Convert to JSON", "Open files", "Help", "Theme"]);
    expect(within(groups[2]).getAllByRole("option")).toHaveLength(2);
    expect(options()[0].querySelector(".palette__hint")?.textContent).toBe("Done");
  });

  it("moves through every group with the arrow keys and stops at both ends", () => {
    render(<Host />);
    expect(active()).toBe(options()[0]);
    expect(options()[0].getAttribute("aria-selected")).toBe("true");
    key("ArrowUp");
    expect(active()).toBe(options()[0]);
    for (let step = 1; step <= 4; step++) {
      key("ArrowDown");
      expect(active()).toBe(options()[step]);
      expect(options().filter((option) => option.getAttribute("aria-selected") === "true")).toHaveLength(1);
    }
    key("ArrowDown");
    expect(active()).toBe(options()[4]);
    key("ArrowUp");
    expect(active()).toBe(options()[3]);
  });

  it.each([
    [0, "b"],
    [1, "json"],
    [2, "open"],
    [3, "help"],
  ])("runs the item at %i with Enter after closing", (steps, name) => {
    render(<Host />);
    for (let step = 0; step < steps; step++) key("ArrowDown");
    key("Enter");
    expect(ran).toHaveBeenCalledWith(name);
    expect(onClose).toHaveBeenCalledOnce();
    expect(onClose.mock.invocationCallOrder[0]).toBeLessThan(ran.mock.invocationCallOrder[0]);
  });

  it("runs the item that is clicked and follows the pointer", () => {
    render(<Host />);
    fireEvent.pointerMove(options()[2], { movementX: 4 });
    expect(active()).toBe(options()[2]);
    fireEvent.click(options()[3]);
    expect(ran).toHaveBeenCalledWith("help");
  });

  it("scrolls to the row that a key, a search or a level marks, never to one under the pointer", () => {
    const scrolled = vi.fn(() => Promise.resolve());
    Element.prototype.scrollIntoView = scrolled;
    const { rerender } = render(<Host />);
    scrolled.mockClear();
    fireEvent.pointerMove(options()[3], { movementY: 4 });
    rerender(<Host extra={[]} />);
    expect(active()).toBe(options()[3]);
    expect(scrolled).not.toHaveBeenCalled();
    const marks = [() => key("ArrowDown"), () => key("Enter"), () => key("ArrowDown"), () => key("Escape"), () => type("he")];
    for (const mark of marks) {
      scrolled.mockClear();
      mark();
      expect(scrolled.mock.contexts).toEqual([active()]);
    }
  });

  it("keeps the row that a key marked when the rows move under a mouse that rests", () => {
    render(<Host />);
    key("ArrowDown");
    fireEvent.pointerMove(options()[3], { movementX: 0, movementY: 0 });
    expect(active()).toBe(options()[1]);
  });

  it("filters as you type, starts again at the first result and says when nothing matches", () => {
    render(<Host />);
    key("ArrowDown");
    type("he");
    expect(names()).toEqual(["Help", "Theme"]);
    expect(active()).toBe(options()[0]);
    type("zzz");
    expect(options()).toEqual([]);
    expect(input().hasAttribute("aria-activedescendant")).toBe(false);
    expect(screen.getByText("Nothing matches “zzz”.")).toBeTruthy();
    key("Enter");
    expect(ran).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("opens an option's values in place, with the current one marked and active", () => {
    render(<Host />);
    type("theme");
    key("Enter");
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByRole("listbox", { name: "Values of Theme" })).toBeTruthy();
    expect(input().getAttribute("aria-label")).toBe("Values of Theme");
    expect(input().value).toBe("");
    expect(names()).toEqual(["System", "Light", "Dark"]);
    expect(active()).toBe(options()[0]);
    expect(options()[0].querySelector(".palette__hint")?.textContent).toBe("Current");
    expect(options()[0].querySelector(".icon--check")).toBeTruthy();
    expect(options()[1].querySelector(".palette__hint, .icon")).toBeNull();
    expect(screen.queryAllByRole("group")).toEqual([]);
  });

  it("changes the value, stays open, and shows and announces the new value on the option", () => {
    render(<Host />);
    type("theme");
    key("Enter");
    key("ArrowDown");
    key("ArrowDown");
    key("Enter");
    expect(onTheme).toHaveBeenCalledWith("dark");
    expect(onClose).not.toHaveBeenCalled();
    expect(input().value).toBe("theme");
    expect(names()).toEqual(["Theme"]);
    expect(active()?.querySelector(".palette__hint")?.textContent).toBe("Dark");
    expect(screen.getByRole("status").textContent).toBe("Theme: Dark");
    key("Enter");
    expect(active()?.querySelector("bdi")?.textContent).toBe("Dark");
  });

  it("forgets the value it announced once you type on, so an empty search says only that nothing matches", () => {
    render(<Host />);
    type("theme");
    key("Enter");
    key("ArrowDown");
    key("Enter");
    expect(screen.getByRole("status").textContent).toMatch(/^Theme: /);
    type("zzz");
    expect(screen.getByRole("status").textContent).not.toContain("Theme");
    type("theme");
    expect(screen.getByRole("status").textContent).toBe("");
  });

  it("filters the values and picks one by click", () => {
    render(<Host />);
    for (let step = 0; step < 4; step++) key("ArrowDown");
    key("Enter");
    type("li");
    expect(names()).toEqual(["Light"]);
    fireEvent.click(options()[0]);
    expect(onTheme).toHaveBeenCalledWith("light");
    expect(names()).toEqual(["b.csv", "Convert to JSON", "Open files", "Help", "Theme"]);
    expect(active()).toBe(options()[4]);
  });

  it("steps back one level with Esc: from the values to the list, then closes", () => {
    render(<Host />);
    const escaped = vi.fn();
    const outside = (e: KeyboardEvent) => e.key === "Escape" && escaped();
    window.addEventListener("keydown", outside);
    type("the");
    key("Enter");
    expect(key("Escape")).toBe(false);
    expect(onClose).not.toHaveBeenCalled();
    expect(onTheme).not.toHaveBeenCalled();
    expect(input().value).toBe("the");
    expect(names()).toEqual(["Theme"]);
    key("Escape");
    expect(onClose).toHaveBeenCalledOnce();
    expect(escaped).not.toHaveBeenCalled();
    window.removeEventListener("keydown", outside);
  });

  it("closes on a press outside it and when the dialog itself closes, never on a press inside", () => {
    render(<Host />);
    const dialog = screen.getByRole("dialog");
    fireEvent.click(input());
    fireEvent.click(screen.getByRole("listbox"));
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.click(dialog);
    expect(onClose).toHaveBeenCalledOnce();
    fireEvent(dialog, new Event("close"));
    expect(onClose).toHaveBeenCalledTimes(2);
    const cancel = new Event("cancel", { cancelable: true });
    fireEvent(dialog, cancel);
    expect(cancel.defaultPrevented).toBe(true);
  });

  it("stays open when text is dragged out of the field", () => {
    render(<Host />);
    fireEvent.pointerDown(input());
    fireEvent.click(screen.getByRole("dialog"));
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.pointerDown(screen.getByRole("dialog"));
    fireEvent.click(screen.getByRole("dialog"));
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("leaves other keys to the field", () => {
    render(<Host />);
    expect(fireEvent.keyDown(input(), { key: "a", code: "KeyA" })).toBe(true);
    expect(fireEvent.keyDown(input(), { key: "Home", code: "Home" })).toBe(true);
  });

  it("keeps its list, which scrolls, out of the Tab order", () => {
    render(<Host />);
    expect(screen.getByRole("listbox").getAttribute("tabindex")).toBe("-1");
  });

  it.each([false, true])("keeps Tab in the field, the only stop of the search (with Shift: %s)", (shiftKey) => {
    render(<Host />);
    expect(fireEvent.keyDown(input(), { key: "Tab", code: "Tab", shiftKey })).toBe(false);
  });

  it("leaves the focus in the field when the list is pressed", () => {
    render(<Host />);
    expect(fireEvent.mouseDown(screen.getByText("Commands"))).toBe(false);
    expect(document.activeElement).toBe(input());
  });

  it.each(["Enter", "Escape"])("leaves the %s of a text composition to the field", (name) => {
    render(<Host />);
    expect(fireEvent.keyDown(input(), { key: name, isComposing: true })).toBe(true);
    expect(ran).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
    key(name);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("announces that nothing matches, in a region that stands on the page before its words", () => {
    render(<Host />);
    const region = screen.getByRole("status");
    expect(region.textContent).toBe("");
    type("zebra");
    expect(region.textContent).toBe(t("paletteNothing", { query: "zebra" }));
    expect(region.className).toBe("palette__none");
    type("");
    expect(region.textContent).toBe("");
    expect(region.className).toBe("visually-hidden");
  });
});
