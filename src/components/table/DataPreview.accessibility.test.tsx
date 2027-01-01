import { act, cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import type { DesktopInspection, Inspection } from "../../ipc.generated";
import previewCss from "../../styles/preview.css?raw";
import { DataPreview } from "./DataPreview";
import { CODES } from "../../testing/locales";
import { inspection } from "../../testing/inspection";

const LONG_VALUE = "This is a very long cell value that certainly exceeds twenty eight characters";
const LONG_NAME = "a-very-long-column-name-that-goes-beyond-the-limit-of-the-header";
function info(over: Partial<Inspection> = {}): Inspection {
  return inspection({
    columns: [
      { name: LONG_NAME, type: "integer", arrowType: "Int64" },
      { name: "b", type: "string", arrowType: "Utf8" },
    ] as DesktopInspection["columns"],
    sample: [
      [LONG_VALUE, "x"],
      ["2", "y"],
      ["3", LONG_VALUE],
    ],
    statsScope: { source: "scan", rows: 3, complete: false },
    ...over,
  });
}

function renderPreview(value: Inspection, lang: Lang = "en", target = "parquet") {
  return render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <DataPreview info={value} target={target} />
    </I18nContext.Provider>,
  );
}

beforeEach(() => {
  const truncated = (el: HTMLElement) => ((el.textContent ?? "").length > 28 && el.matches(".data__name, .data__value") ? 1 : 0);
  vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockImplementation(function (this: HTMLElement) {
    return 100 + truncated(this) * 50;
  });
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(100);
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
  document.documentElement.removeAttribute("dir");
});

const chips = () => [...document.querySelectorAll<HTMLElement>(".data__col")];
const longCells = () => [...document.querySelectorAll<HTMLElement>("td .data__value")].filter((v) => (v.textContent ?? "").length > 28);
const tipText = () => document.querySelector(".tooltip")?.textContent ?? null;
const card = (chip: HTMLElement) => document.getElementById(chip.getAttribute("aria-describedby")!)!;

describe("column header accessible text", () => {
  it("names the column and its type, and describes it with its card", () => {
    renderPreview(info());
    expect(chips().map((c) => c.textContent)).toEqual([`${LONG_NAME}, Whole number`, "b, Text"]);
    expect(card(chips()[1]).getAttribute("role")).toBe("tooltip");
    expect(card(chips()[1]).textContent).toContain("Stored in Parquet as STRING");
  });

  it("says once, in hidden text, what the header icons mean", () => {
    renderPreview(info());
    const hint = [...document.querySelectorAll(".visually-hidden")].filter((e) => e.textContent === makeTranslator("en")("headerHint"));
    expect(hint).toHaveLength(1);
  });
});

describe.each(CODES)("truncated names and values in %s", (lang) => {
  it("shows the full column name in the header card on keyboard focus", () => {
    renderPreview(info(), lang);
    const chip = chips()[0];
    vi.spyOn(chip, "matches").mockReturnValue(true);
    act(() => chip.focus());
    expect(card(chip).hasAttribute("data-open")).toBe(true);
    expect(card(chip).textContent).toContain(LONG_NAME);
  });

  it("keeps the name out of the card of a column whose name fits", () => {
    renderPreview(info(), lang);
    expect(card(chips()[1]).textContent!.startsWith(makeTranslator(lang)("columnTypeString"))).toBe(true);
  });

  it("makes a truncated value focusable and shows its full text in a tooltip", () => {
    vi.useFakeTimers();
    renderPreview(info(), lang);
    const cell = longCells()[0];
    expect(cell.getAttribute("tabindex")).toBe("0");
    vi.spyOn(cell, "matches").mockReturnValue(true);
    act(() => cell.focus());
    act(() => void vi.advanceTimersByTime(10));
    expect(tipText()).toBe(LONG_VALUE);
    fireEvent.keyDown(document, { key: "Escape" });
    expect(tipText()).toBeNull();
  });
});

describe("truncated cell navigation", () => {
  it("leaves short values out of the tab order and without a title", () => {
    renderPreview(info());
    const short = [...document.querySelectorAll<HTMLElement>("td .data__value")].filter((v) => (v.textContent ?? "").length <= 28);
    expect(short.every((v) => !v.hasAttribute("tabindex"))).toBe(true);
    expect(document.querySelectorAll("td[title], th[title]")).toHaveLength(0);
  });

  it("wraps only the truncated values in a tooltip anchor", () => {
    renderPreview(info());
    expect(document.querySelectorAll("td .tooltip-anchor")).toHaveLength(2);
  });

  it("draws a focus ring on a focusable value", () => {
    expect(previewCss).toContain(".data__value[tabindex]:focus-visible {");
  });

  it("keeps one tab stop among truncated values and moves with the arrow keys", () => {
    renderPreview(info());
    const cells = longCells();
    expect(cells.map((c) => c.getAttribute("tabindex"))).toEqual(["0", "-1"]);
    act(() => cells[0].focus());
    fireEvent.keyDown(cells[0], { key: "ArrowRight" });
    expect(document.activeElement).toBe(cells[1]);
    expect(cells.map((c) => c.getAttribute("tabindex"))).toEqual(["-1", "0"]);
    fireEvent.keyDown(cells[1], { key: "ArrowLeft" });
    expect(document.activeElement).toBe(cells[0]);
    fireEvent.keyDown(cells[0], { key: "ArrowDown" });
    expect(document.activeElement).toBe(cells[1]);
    fireEvent.keyDown(cells[1], { key: "ArrowUp" });
    expect(document.activeElement).toBe(cells[0]);
    fireEvent.keyDown(cells[0], { key: "End" });
    expect(document.activeElement).toBe(cells[1]);
    fireEvent.keyDown(cells[1], { key: "Home" });
    expect(document.activeElement).toBe(cells[0]);
  });

  it("stays on the first and last truncated value at the ends without errors", () => {
    const onError = vi.fn((e: ErrorEvent) => e.preventDefault());
    window.addEventListener("error", onError);
    renderPreview(info());
    const cells = longCells();
    act(() => cells[0].focus());
    fireEvent.keyDown(cells[0], { key: "ArrowLeft" });
    expect(document.activeElement).toBe(cells[0]);
    act(() => cells[1].focus());
    fireEvent.keyDown(cells[1], { key: "ArrowRight" });
    expect(document.activeElement).toBe(cells[1]);
    window.removeEventListener("error", onError);
    expect(onError).not.toHaveBeenCalled();
  });

  it("swaps the horizontal arrows in a right-to-left layout", () => {
    document.documentElement.dir = "rtl";
    renderPreview(info(), "ar");
    const cells = longCells();
    act(() => cells[0].focus());
    fireEvent.keyDown(cells[0], { key: "ArrowLeft" });
    expect(document.activeElement).toBe(cells[1]);
  });

  it("ignores other keys and keys pressed outside a truncated value", () => {
    renderPreview(info());
    const cells = longCells();
    act(() => cells[1].focus());
    expect(fireEvent.keyDown(cells[1], { key: "a" })).toBe(true);
    expect(document.activeElement).toBe(cells[1]);
    const plain = document.querySelector<HTMLElement>("tbody td")!;
    expect(fireEvent.keyDown(plain, { key: "ArrowRight" })).toBe(true);
    expect(document.activeElement).toBe(cells[1]);
  });

  it("prevents the default scrolling of the keys it handles", () => {
    renderPreview(info());
    const cells = longCells();
    act(() => cells[0].focus());
    expect(fireEvent.keyDown(cells[0], { key: "ArrowDown" })).toBe(false);
  });
});

describe.each(["ltr", "rtl"])("app shortcuts over the data table in a %s window", (dir) => {
  it.each([{ altKey: true }, { ctrlKey: true }, { metaKey: true }])("leaves a chord with %o to the window", (modifier) => {
    document.documentElement.dir = dir;
    renderPreview(info());
    for (const [element, key] of [
      [chips()[0], "ArrowRight"],
      [chips()[0], "End"],
      [longCells()[0], "ArrowDown"],
      [longCells()[0], "ArrowUp"],
    ] as const) {
      element.focus();
      expect(fireEvent.keyDown(element, { key, ...modifier }), key).toBe(true);
      expect(document.activeElement, key).toBe(element);
    }
  });
});
