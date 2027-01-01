import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ invoke: (_cmd: string, _args: unknown): Promise<unknown> => Promise.resolve(null) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args: unknown) => host.invoke(cmd, args) }));

import { makeTranslator } from "../../i18n";
import { NO_DIALECT } from "../../state";
import { PHASES } from "../../testing/stagePanels";
import { asWritten, columns, readyPhase, tableStage, typedTable, writtenReadings } from "../../testing/tableViews";

const t = makeTranslator("en");
const frame = window.innerWidth;
const scrolled = vi.fn();
let readings = writtenReadings();

beforeEach(() => {
  readings = writtenReadings();
  host.invoke = readings.invoke;
  Element.prototype.scrollIntoView = function into(this: Element, options?: boolean | ScrollIntoViewOptions) {
    scrolled(this.textContent, options);
  };
});

afterEach(async () => {
  await readings.release();
  cleanup();
  scrolled.mockClear();
  window.innerWidth = frame;
});

afterAll(() => {
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
});

const info = typedTable();
const inspectionOf = (...types: Parameters<typeof columns>) => typedTable("csv", { columns: columns(...types), sample: [types.map(() => "1")] });
const inspect = () => screen.getByRole("button", { name: t("inspect") });
const outline = () => screen.queryByRole("navigation", { name: "Columns" });
const rows = () => within(outline()!).getAllByRole("button");
const headers = () => [...document.querySelectorAll<HTMLElement>(".data thead th[data-type]")];
const currentCells = () => [...document.querySelectorAll(".data tbody td[data-current]")].map((cell) => cell.textContent);

describe("the Columns outline", () => {
  it("takes the place of the Conversions list only while Inspect is open", () => {
    render(tableStage(readyPhase(info)));
    expect(outline()).toBeNull();
    fireEvent.click(inspect());
    expect(outline()!.getAttribute("data-region")).toBe("outline");
    expect(outline()!.parentElement!.className).toBe("frame__body");
    expect(outline()!.nextElementSibling!.className).toBe("frame__main");
    expect(screen.queryByRole("navigation", { name: t("conversions") })).toBeNull();
    fireEvent.click(inspect());
    expect(outline()).toBeNull();
  });

  it("heads the list with the count and gives one row per column, with its type", () => {
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    expect(within(outline()!).getByRole("heading", { level: 2 }).textContent).toBe("Columns3");
    expect(rows().map((row) => row.querySelector(".outline__name")!.textContent)).toEqual(["price", "day", "note"]);
    expect(rows().map((row) => row.querySelector(".icon")!.className)).toEqual(["icon icon--float", "icon icon--date", "icon icon--text"]);
    expect(rows().map((row) => row.textContent)).toEqual(["price, Decimal number", "day, Date", "note, Text"]);
  });

  it("says how many shown values of a column differ once the file was read as written", async () => {
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    expect(outline()!.querySelector(".outline__differ")).toBeNull();
    await readings.asked[0].answer(asWritten(info));
    expect(rows().map((row) => row.querySelector(".outline__differ")?.lastChild!.textContent ?? "")).toEqual(["1 differs", "2 differ", ""]);
    expect(rows()[1].textContent).toBe("day, 2 differ, Date");
  });

  it("keeps a name whole and in its own order in the Arabic tooltip", () => {
    render(tableStage(readyPhase(inspectionOf(["Share (%)", "float"], ["a\u202Eb", "string"])), {}, "ar"));
    fireEvent.click(screen.getByRole("button", { name: makeTranslator("ar")("inspect") }));
    vi.useFakeTimers();
    const tips = [...document.querySelectorAll<HTMLElement>("[data-column]")].map((row) => {
      fireEvent.mouseEnter(row);
      act(() => void vi.advanceTimersByTime(300));
      const shown = document.querySelector(".tooltip")!.textContent!.split(" · ")[0];
      fireEvent.mouseLeave(row);
      act(() => void vi.advanceTimersByTime(300));
      return shown;
    });
    vi.useRealTimers();
    expect(tips).toEqual(["\u2068Share (%)\u2069", "\u2068a<U+202E>b\u2069"]);
  });

  it("names the column, its type and the count in a tooltip on hover and on keyboard focus, with no title", async () => {
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    await readings.asked[0].answer(asWritten(info));
    vi.useFakeTimers();
    const tip = () => document.querySelector(".tooltip")?.textContent ?? null;
    try {
      fireEvent.mouseEnter(rows()[1]);
      act(() => void vi.advanceTimersByTime(300));
      expect(tip()).toBe("day · Date · 2 of the values shown differ");
      fireEvent.mouseLeave(rows()[1]);
      act(() => void vi.advanceTimersByTime(300));
      expect(tip()).toBeNull();
      const row = rows()[2];
      const matches = row.matches.bind(row);
      vi.spyOn(row, "matches").mockImplementation((selector) => selector === ":focus-visible" || matches(selector));
      act(() => row.focus());
      act(() => void vi.advanceTimersByTime(10));
      expect(tip()).toBe("note · Text");
      expect(rows().some((row) => row.hasAttribute("title"))).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it.each([
    ["en", "abc<U+202E>xyz · Text"],
    ["ar", "\u2068abc<U+202E>xyz\u2069 · نص"],
  ] as const)("writes out the direction controls of a column's name in the %s tooltip", (lang, label) => {
    const spoofed = typedTable("csv", { columns: columns(["abc\u202Exyz", "string"]), sample: [["a"]] });
    render(tableStage(readyPhase(spoofed), {}, lang));
    vi.useFakeTimers();
    try {
      fireEvent.click(screen.getByRole("button", { name: makeTranslator(lang)("inspect") }));
      fireEvent.mouseEnter(document.querySelector("[data-column]")!);
      act(() => void vi.advanceTimersByTime(300));
      expect(document.querySelector(".tooltip")?.textContent).toBe(label);
    } finally {
      vi.useRealTimers();
    }
  });

  it("marks the chosen column current in the list, the header and the cells, and scrolls it into view", () => {
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    expect(rows().some((row) => row.hasAttribute("aria-current"))).toBe(false);
    expect(document.querySelector(".data [data-current]")).toBeNull();
    fireEvent.click(rows()[1]);
    expect(rows().map((row) => row.getAttribute("aria-current"))).toEqual([null, "true", null]);
    expect(headers().map((header) => header.hasAttribute("data-current"))).toEqual([false, true, false]);
    expect(currentCells()).toEqual(["2024-04-03", "nullnull value"]);
    expect(scrolled).toHaveBeenCalledTimes(1);
    expect(scrolled.mock.calls[0][0]).toContain("day");
    expect(scrolled.mock.calls[0][1]).toEqual({ block: "nearest", inline: "center" });
  });

  it("leaves the arrow keys of the header working, from the chosen column", () => {
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    fireEvent.click(rows()[1]);
    const buttons = headers().map((header) => header.querySelector<HTMLElement>(".data__col")!);
    expect(buttons.map((button) => button.tabIndex)).toEqual([-1, 0, -1]);
    buttons[1].focus();
    fireEvent.keyDown(buttons[1], { key: "ArrowRight" });
    expect(document.activeElement).toBe(buttons[2]);
    fireEvent.keyDown(buttons[2], { key: "Home" });
    expect(document.activeElement).toBe(buttons[0]);
    fireEvent.keyDown(buttons[0], { key: "End" });
    expect(document.activeElement).toBe(buttons[2]);
    expect(rows()[1].getAttribute("aria-current")).toBe("true");
  });

  it("scrolls the current column back into view and gives it the header's tab stop when it is chosen again", () => {
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    fireEvent.click(rows()[1]);
    const buttons = headers().map((header) => header.querySelector<HTMLElement>(".data__col")!);
    buttons[1].focus();
    fireEvent.keyDown(buttons[1], { key: "ArrowRight" });
    expect(buttons.map((button) => button.tabIndex)).toEqual([-1, -1, 0]);
    scrolled.mockClear();
    fireEvent.click(rows()[1]);
    expect(buttons.map((button) => button.tabIndex)).toEqual([-1, 0, -1]);
    expect(scrolled).toHaveBeenCalledTimes(1);
    expect(scrolled.mock.calls[0][0]).toContain("day");
    expect(rows().map((row) => row.getAttribute("aria-current"))).toEqual([null, "true", null]);
  });

  it("moves through its rows with the arrow keys, Home and End, with one tab stop", () => {
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    expect(rows().map((row) => row.tabIndex)).toEqual([0, -1, -1]);
    rows()[0].focus();
    fireEvent.keyDown(rows()[0], { key: "ArrowDown" });
    expect(document.activeElement).toBe(rows()[1]);
    fireEvent.keyDown(rows()[1], { key: "End" });
    expect(document.activeElement).toBe(rows()[2]);
    fireEvent.keyDown(rows()[2], { key: "ArrowUp" });
    fireEvent.keyDown(rows()[1], { key: "Home" });
    expect(document.activeElement).toBe(rows()[0]);
    act(() => rows()[2].focus());
    fireEvent.click(rows()[2]);
    expect(rows().map((row) => row.tabIndex)).toEqual([-1, -1, 0]);
  });

  it("keeps the tab stop on the row that has the focus, and gives it back to the chosen one", () => {
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    fireEvent.click(rows()[1]);
    act(() => rows()[1].focus());
    fireEvent.keyDown(rows()[1], { key: "End" });
    expect(rows().map((row) => row.tabIndex)).toEqual([-1, -1, 0]);
    act(() => rows()[2].blur());
    expect(rows().map((row) => row.tabIndex)).toEqual([-1, 0, -1]);
  });

  it("forgets the chosen column when another file opens", () => {
    const view = render(tableStage(readyPhase(info, "/d/first.csv")));
    fireEvent.click(inspect());
    fireEvent.click(rows()[2]);
    view.rerender(tableStage(readyPhase(info, "/d/second.csv")));
    fireEvent.click(inspect());
    expect(rows().some((row) => row.hasAttribute("aria-current"))).toBe(false);
    expect(document.querySelector(".data [data-current]")).toBeNull();
  });

  it.each([
    ["csv", "Types detected from the first 10,000 rows."],
    ["fwf", "Types detected from the first 10,000 rows."],
    ["parquet", "Types set by the file."],
    ["xlsx", "Types set by the file."],
  ])("ends a typed %s table with where its types come from", (format, sentence) => {
    render(tableStage(readyPhase(typedTable(format), `/d/orders.${format}`)));
    fireEvent.click(inspect());
    expect(outline()!.querySelector(".outline__foot")!.textContent).toBe(sentence);
  });

  it("ends a table read as text by saying so", () => {
    const text = typedTable("csv", { columns: columns(["price", "string"], ["day", "string"], ["note", "string"]) });
    render(tableStage(readyPhase(text), { dialect: { ...NO_DIALECT, allStrings: true } }));
    fireEvent.click(inspect());
    expect(outline()!.querySelector(".outline__foot")!.textContent).toBe("Every column is read as text.");
  });

  it("lists the columns of the result that was read back, with no count of differences", () => {
    const back = typedTable("parquet", { columns: columns(["price", "float"], ["day", "date"]), sample: [["129", "2024-04-03"]] });
    render(tableStage({ ...PHASES.done, info, readBack: back }));
    fireEvent.click(inspect());
    expect(rows().map((row) => row.textContent)).toEqual(["price, Decimal number", "day, Date"]);
    expect(outline()!.querySelector(".outline__foot")!.textContent).toBe("Types set by the file.");
    expect(readings.asked).toEqual([]);
  });

  it("has no outline for a file that is neither a table nor a picture", () => {
    render(tableStage(readyPhase(typedTable("csv", { columns: [], sample: [] }))));
    fireEvent.click(inspect());
    expect(screen.queryByRole("navigation", { name: "Columns" })).toBeNull();
    expect(document.querySelector(".frame__body > .outline")).toBeNull();
  });

  it("uses the list's width and handle, named for the outline", () => {
    window.innerWidth = 1440;
    render(tableStage(readyPhase(info)));
    expect(screen.queryByRole("separator", { name: "Width of the outline" })).toBeNull();
    fireEvent.click(inspect());
    const handle = screen.getByRole("separator", { name: "Width of the outline" });
    expect(handle.getAttribute("data-side")).toBe("list");
    expect(document.querySelector<HTMLElement>(".frame__body")!.style.getPropertyValue("--list-w")).toBe("240px");
    expect(screen.queryByRole("separator", { name: t("widthList") })).toBeNull();
  });

  it("holds its handle inside its own landmark, after its rows", () => {
    window.innerWidth = 1440;
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    const handle = screen.getByRole("separator", { name: "Width of the outline" });
    expect(handle.closest("nav")).toBe(outline());
    expect(outline()!.lastElementChild).toBe(handle);
    expect(rows().length).toBeGreaterThan(0);
  });

  it("draws no handle for the outline where the Conversions list has none beside an open panel", () => {
    window.innerWidth = 1100;
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    expect(screen.queryByRole("separator", { name: "Width of the outline" })).toBeNull();
    expect(document.querySelector<HTMLElement>(".frame__body")!.style.getPropertyValue("--list-w")).toBe("");
  });
});
