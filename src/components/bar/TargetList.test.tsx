import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { useKeymap } from "../../hooks/useKeymap";
import { makeTranslator } from "../../i18n";
import { KEYMAP } from "../../keymap";
import { setPlatform } from "../../platform";
import { TargetList, type Target } from "./TargetList";

const t = makeTranslator("en");
const targets = [
  { value: "parquet", label: "Parquet" },
  { value: "csv", label: "CSV" },
  { value: "xlsx", label: "XLSX" },
  { value: "avro", label: "Avro", beta: true },
];
const onCancel = vi.fn();

function Harness(props: { targets?: Target[]; target?: string; setTarget?: (target: string) => void; title?: string }) {
  useKeymap(KEYMAP, { cancel: onCancel });
  return (
    <I18nContext.Provider value={t}>
      <TargetList targets={props.targets ?? targets} target={props.target ?? "parquet"} setTarget={props.setTarget ?? vi.fn()} title={props.title} />
    </I18nContext.Provider>
  );
}

const press = (key: string, init: KeyboardEventInit = {}) =>
  fireEvent.keyDown(document.activeElement ?? document.body, { key, ...init });
const button = () => screen.getByRole("button", { name: /^Convert to: / });
const active = () => screen.getByRole("listbox").querySelector("[data-active]")?.getAttribute("data-value");

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  setPlatform("windows");
});

describe("target list", () => {
  it("names its row for the screen reader, on Linux without the attribute that takes the focused state from the list there", () => {
    const shown = (attribute: string) => document.getElementById(screen.getByRole("listbox").getAttribute(attribute) ?? "")?.textContent;
    render(<Harness />);
    fireEvent.click(button());
    press("ArrowDown");
    expect(shown("aria-activedescendant")).toBe("CSV");
    cleanup();
    setPlatform("linux");
    render(<Harness />);
    fireEvent.click(button());
    press("ArrowDown");
    expect(shown("data-current-row")).toBe("CSV");
    expect(screen.getByRole("listbox").hasAttribute("aria-activedescendant")).toBe(false);
  });

  it("is a button that names the target and opens a listbox", () => {
    render(<Harness />);
    expect(button().getAttribute("aria-label")).toBe("Convert to: Parquet. Choose target");
    expect(button().getAttribute("aria-haspopup")).toBe("listbox");
    expect(button().getAttribute("aria-expanded")).toBe("false");
    expect(button().getAttribute("aria-keyshortcuts")).toBe("Control+T");
    expect(screen.queryByRole("listbox")).toBeNull();
    fireEvent.click(button());
    expect(button().getAttribute("aria-expanded")).toBe("true");
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Parquet",
      "CSV",
      "XLSX",
      "Avro (beta)",
    ]);
    expect(screen.getByRole("option", { name: "Parquet" }).getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(screen.getByRole("listbox"));
  });

  it("scrolls to the row that opens or a key marks, never to one under the pointer", () => {
    const scrolled = vi.fn();
    Element.prototype.scrollIntoView = scrolled;
    render(<Harness target="csv" />);
    fireEvent.click(button());
    expect(scrolled.mock.contexts).toEqual([screen.getByRole("option", { name: "CSV" })]);
    fireEvent.pointerMove(screen.getByRole("option", { name: "XLSX" }), { movementY: 4 });
    expect(active()).toBe("xlsx");
    expect(scrolled).toHaveBeenCalledTimes(1);
    press("ArrowDown");
    press("p");
    expect(scrolled.mock.contexts.slice(1)).toEqual([
      screen.getByRole("option", { name: "Avro (beta)" }),
      screen.getByRole("option", { name: "Parquet" }),
    ]);
  });

  it("keeps the row that a key marked when the list moves under a mouse that rests", () => {
    render(<Harness target="csv" />);
    fireEvent.click(button());
    press("End");
    fireEvent.pointerMove(screen.getByRole("option", { name: "XLSX" }), { movementX: 0, movementY: 0 });
    expect(active()).toBe("avro");
  });

  it("chooses with the keyboard alone: the shortcut, two letters, Enter", () => {
    const setTarget = vi.fn();
    render(<Harness setTarget={setTarget} />);
    press("t", { code: "KeyT", ctrlKey: true });
    expect(screen.getByRole("listbox").hasAttribute("data-dismissable")).toBe(true);
    press("x");
    press("l");
    expect(active()).toBe("xlsx");
    press("Enter");
    expect(setTarget).toHaveBeenCalledWith("xlsx");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(document.activeElement).toBe(button());
  });

  it("finds a format by its full name when the list shows a short one", () => {
    render(
      <I18nContext.Provider value={t}>
        <TargetList targets={[{ value: "csv", label: "CSV" }, { value: "xlsx", label: "XLSX" }]} target="csv" setTarget={vi.fn()} />
      </I18nContext.Provider>,
    );
    fireEvent.click(button());
    for (const letter of "excel") press(letter);
    expect(active()).toBe("xlsx");
  });

  it("moves with the arrows, Home and End", () => {
    render(<Harness target="csv" />);
    fireEvent.click(button());
    expect(active()).toBe("csv");
    press("ArrowDown");
    expect(active()).toBe("xlsx");
    press("End");
    expect(active()).toBe("avro");
    press("ArrowDown");
    expect(active()).toBe("avro");
    press("Home");
    expect(active()).toBe("parquet");
    press("ArrowUp");
    expect(active()).toBe("parquet");
  });

  it("matches the label as well as the token", () => {
    render(<Harness targets={[{ value: "m4a", label: "M4A" }, { value: "markdown", label: "MD" }]} target="m4a" />);
    fireEvent.click(button());
    press("m");
    press("d");
    expect(active()).toBe("markdown");
  });

  it("closes on Escape, returns focus and leaves the conversion alone", () => {
    const setTarget = vi.fn();
    render(<Harness setTarget={setTarget} />);
    fireEvent.click(button());
    press("ArrowDown");
    press("Escape");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(document.activeElement).toBe(button());
    expect(setTarget).not.toHaveBeenCalled();
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("closes on Escape from anywhere", () => {
    render(<Harness />);
    fireEvent.click(button());
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(document.activeElement).toBe(button());
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("closes when the pointer goes elsewhere", () => {
    render(<Harness />);
    fireEvent.click(button());
    fireEvent.pointerDown(document.body);
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("chooses with a click", () => {
    const setTarget = vi.fn();
    render(<Harness setTarget={setTarget} />);
    fireEvent.click(button());
    fireEvent.click(screen.getByRole("option", { name: "Avro (beta)" }));
    expect(setTarget).toHaveBeenCalledWith("avro");
  });

  it("mutes the beta suffix, keeps it out of the isolated name and says it in the button's name", () => {
    render(<Harness target="avro" />);
    expect(button().getAttribute("aria-label")).toBe("Convert to: Avro, beta. Choose target");
    expect(button().querySelector("bdi")?.textContent).toBe("Avro");
    expect(button().querySelector(".targetlist__beta")?.textContent).toBe("(beta)");
    expect(button().textContent).toBe("Avro (beta)");
    fireEvent.click(button());
    const option = screen.getByRole("option", { name: "Avro (beta)" });
    expect(option.querySelector("bdi")?.textContent).toBe("Avro");
    expect(screen.getByRole("option", { name: "CSV" }).querySelector(".targetlist__beta")).toBeNull();
  });

  it("starts the list at the button, not at the label", () => {
    render(<Harness />);
    fireEvent.click(button());
    expect(screen.getByRole("listbox").parentElement).toBe(button().closest(".targetlist__anchor"));
    expect(document.querySelector(".targetlist__label")?.closest(".targetlist__anchor")).toBeNull();
  });

  it("asks for a format and takes the file focus while none is chosen", () => {
    render(<Harness target="" />);
    expect(button().getAttribute("aria-label")).toBe("Convert to: not chosen. Choose a format");
    expect(button().textContent).toBe("Choose a format");
    expect(button().getAttribute("data-focus")).toBe("file");
    expect(button().hasAttribute("data-unset")).toBe(true);
    fireEvent.click(button());
    expect(active()).toBe("parquet");
    expect(screen.queryByRole("option", { selected: true })).toBeNull();
  });

  it("keeps the file focus off the list once a format is chosen", () => {
    render(<Harness />);
    expect(button().hasAttribute("data-focus")).toBe(false);
    expect(button().hasAttribute("data-unset")).toBe(false);
  });
});
