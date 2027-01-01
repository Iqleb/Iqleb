import { act, cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import type { DesktopInspection, Inspection } from "../../ipc.generated";
import { DataPreview } from "./DataPreview";
import { CARD_HOVER_MS } from "./TypeCard";
import { inspection } from "../../testing/inspection";

function info(format = "csv"): Inspection {
  return inspection({
    format: format as DesktopInspection["format"],
    columns: [
      { name: "id", type: "integer", arrowType: "Int64" },
      { name: "city", type: "string", arrowType: "Utf8" },
      { name: "paid", type: "boolean", arrowType: "Boolean" },
    ] as DesktopInspection["columns"],
    sample: [
      ["1", "Oslo", "true"],
      ["2", null, "false"],
    ],
    statsScope: { source: "scan", rows: 2, complete: false },
  });
}

function show(lang: Lang = "en", format = "csv") {
  return render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <DataPreview info={info(format)} target="parquet" path="/d/orders.csv" />
    </I18nContext.Provider>,
  );
}

const chips = () => [...document.querySelectorAll<HTMLElement>(".data__col")];
const card = (chip: HTMLElement) => document.getElementById(chip.getAttribute("aria-describedby")!)!;
const openCards = () => [...document.querySelectorAll(".typecard[data-open]")];
const rect = (left: number, right: number, top = 0, bottom = 0) => ({
  left,
  right,
  top,
  bottom,
  width: right - left,
  height: bottom - top,
  x: left,
  y: top,
  toJSON: () => ({}),
});
const at = (e: Element, box: ReturnType<typeof rect>) => vi.spyOn(e, "getBoundingClientRect").mockReturnValue(box);
const drawn = (e: HTMLElement, x = 0, y = 0) =>
  vi.spyOn(e, "getBoundingClientRect").mockImplementation(() => {
    const left = x + (Number.parseFloat(e.style.left) || 0);
    const top = y + (Number.parseFloat(e.style.top) || 0);
    return rect(left, left + 220, top, top + 90);
  });
const placed = (e: HTMLElement) => [e.style.left, e.style.top];

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
  document.documentElement.removeAttribute("dir");
});

describe("column type card", () => {
  it("is a tooltip that describes its column header, closed until asked for", () => {
    show();
    for (const chip of chips()) {
      expect(chip.tagName).toBe("BUTTON");
      expect(card(chip).getAttribute("role")).toBe("tooltip");
      expect(card(chip).parentElement).toBe(chip.parentElement);
    }
    expect(openCards()).toHaveLength(0);
  });

  it("leads with the type's icon and word", () => {
    show();
    const first = card(chips()[0]);
    expect(first.firstElementChild!.className).toBe("icon icon--integer");
    expect(first.firstElementChild!.getAttribute("aria-hidden")).toBe("true");
    expect(first.querySelector("strong")!.textContent).toBe("Whole number");
    expect(card(chips()[1]).querySelector("strong")!.textContent).toBe("Text");
    expect(card(chips()[2]).querySelector("strong")!.textContent).toBe("True or false");
  });

  it.each([
    ["en", ["Whole number", "Text", "True or false"]],
    ["ar", ["عدد صحيح", "نص", "صواب أو خطأ"]],
    ["es", ["Número entero", "Texto", "Verdadero o falso"]],
    ["fr", ["Nombre entier", "Texte", "Vrai ou faux"]],
  ] as [Lang, string[]][])("uses plain type words in %s", (lang, words) => {
    show(lang);
    expect(chips().map((chip) => card(chip).querySelector("strong")!.textContent)).toEqual(words);
  });

  it("opens after a pause on hover and closes when the pointer leaves", () => {
    vi.useFakeTimers();
    show();
    const header = chips()[1].parentElement!;
    fireEvent.mouseEnter(header);
    act(() => void vi.advanceTimersByTime(CARD_HOVER_MS - 1));
    expect(openCards()).toHaveLength(0);
    act(() => void vi.advanceTimersByTime(1));
    expect(openCards()).toEqual([card(chips()[1])]);
    fireEvent.mouseLeave(header);
    expect(openCards()).toHaveLength(0);
  });

  it("does not open when the pointer only passes over", () => {
    vi.useFakeTimers();
    show();
    const header = chips()[0].parentElement!;
    fireEvent.mouseEnter(header);
    act(() => void vi.advanceTimersByTime(CARD_HOVER_MS - 100));
    fireEvent.mouseLeave(header);
    act(() => void vi.advanceTimersByTime(CARD_HOVER_MS));
    expect(openCards()).toHaveLength(0);
  });

  it("waits while a tooltip lies between the pointer and the header, and stays closed after a press that closed it", () => {
    vi.useFakeTimers();
    show();
    const chip = chips()[1];
    const header = chip.parentElement!;
    const bubble = document.body.appendChild(document.createElement("div"));
    bubble.className = "tooltip";
    at(bubble, rect(0, 80, 100, 124));
    fireEvent.mouseEnter(header, { clientX: 40, clientY: 110 });
    fireEvent.mouseMove(header, { clientX: 41, clientY: 110 });
    act(() => void vi.advanceTimersByTime(CARD_HOVER_MS));
    expect(openCards()).toHaveLength(0);
    fireEvent.mouseMove(header, { clientX: 41, clientY: 130 });
    act(() => void vi.advanceTimersByTime(CARD_HOVER_MS));
    expect(openCards()).toEqual([card(chip)]);
    fireEvent.mouseLeave(header);
    fireEvent.mouseEnter(header, { clientX: 40, clientY: 110 });
    bubble.remove();
    fireEvent.click(chip);
    fireEvent.click(chip);
    fireEvent.mouseMove(header, { clientX: 42, clientY: 110 });
    act(() => void vi.advanceTimersByTime(CARD_HOVER_MS));
    expect(openCards()).toHaveLength(0);
  });

  it("opens at once on keyboard focus, follows the arrow keys and closes on blur", () => {
    show();
    const [first, second] = chips();
    vi.spyOn(first, "matches").mockReturnValue(true);
    vi.spyOn(second, "matches").mockReturnValue(true);
    act(() => first.focus());
    expect(openCards()).toEqual([card(first)]);
    fireEvent.keyDown(first, { key: "ArrowRight" });
    expect(document.activeElement).toBe(second);
    expect(openCards()).toEqual([card(second)]);
    act(() => second.blur());
    expect(openCards()).toHaveLength(0);
  });

  it("stays closed when a pointer press moves focus to the header", () => {
    show();
    vi.spyOn(chips()[0], "matches").mockReturnValue(false);
    act(() => chips()[0].focus());
    expect(openCards()).toHaveLength(0);
  });

  it("opens and closes on a press, and closes on Escape", () => {
    show();
    const chip = chips()[2];
    fireEvent.click(chip);
    expect(openCards()).toEqual([card(chip)]);
    fireEvent.click(chip);
    expect(openCards()).toHaveLength(0);
    fireEvent.click(chip);
    fireEvent.keyDown(document, { key: "Escape" });
    expect(openCards()).toHaveLength(0);
  });

  it("leaves Escape to the shell, as a tooltip does", () => {
    show();
    fireEvent.click(chips()[0]);
    const escape = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    act(() => void document.dispatchEvent(escape));
    expect(openCards()).toHaveLength(0);
    expect(escape.defaultPrevented).toBe(false);
  });

  it("puts where the type came from before where it goes", () => {
    show();
    const lines = [...card(chips()[0]).querySelectorAll(":scope > span:not(.icon)")];
    expect(lines.map((line) => line.textContent)).toEqual(["Guessed from the first 10,000 rows", "Stored in Parquet as INT64"]);
    expect(lines[0].hasAttribute("data-origin")).toBe(true);
    expect(lines[1].hasAttribute("data-target")).toBe(true);
  });

  it("shows one card at a time", () => {
    show();
    fireEvent.click(chips()[0]);
    fireEvent.click(chips()[1]);
    expect(openCards()).toEqual([card(chips()[1])]);
  });

  it("hangs below its header, held to the table's width and not to its height", () => {
    show();
    at(document.querySelector(".data__scroll")!, rect(0, 400, 100, 200));
    at(document.documentElement, rect(0, 400, 0, 600));
    const [first, , last] = chips();
    at(first.closest("th")!, rect(44, 120, 100, 136));
    drawn(card(first));
    fireEvent.click(first);
    expect(placed(card(first))).toEqual(["38px", "140px"]);
    at(last.closest("th")!, rect(300, 400, 100, 136));
    drawn(card(last));
    fireEvent.click(last);
    expect(placed(card(last))).toEqual(["176px", "140px"]);
  });

  it("hangs from the other edge in a right-to-left layout", () => {
    document.documentElement.dir = "rtl";
    show("ar");
    at(document.querySelector(".data__scroll")!, rect(0, 400, 100, 200));
    at(document.documentElement, rect(0, 400, 0, 600));
    const [first, , last] = chips();
    at(first.closest("th")!, rect(280, 356, 100, 136));
    drawn(card(first));
    fireEvent.click(first);
    expect(placed(card(first))).toEqual(["142px", "140px"]);
    at(last.closest("th")!, rect(0, 100, 100, 136));
    drawn(card(last));
    fireEvent.click(last);
    expect(placed(card(last))).toEqual(["4px", "140px"]);
  });

  it("opens above its header when the stage has no room below", () => {
    show();
    at(document.querySelector(".data__scroll")!, rect(0, 400, 100, 200));
    at(document.documentElement, rect(0, 400, 0, 210));
    const first = chips()[0];
    at(first.closest("th")!, rect(44, 120, 100, 136));
    drawn(card(first));
    fireEvent.click(first);
    expect(placed(card(first))).toEqual(["38px", "6px"]);
  });

  it.each([
    ["above the stage when the window has room there", 80, rect(44, 120, 100, 136), "6px"],
    ["below the header otherwise", 0, rect(44, 120, 60, 96), "100px"],
  ])("never covers its header when the stage has no room on either side: %s", (_, stageTop, header, top) => {
    show();
    at(document.querySelector(".data__scroll")!, rect(0, 400, header.top, 180));
    at(document.documentElement, rect(0, 400, stageTop, 180));
    const first = chips()[0];
    at(first.closest("th")!, header);
    drawn(card(first));
    fireEvent.click(first);
    expect(placed(card(first))).toEqual(["38px", top]);
  });

  it("follows its header while the page scrolls, and measures from where it is drawn", () => {
    show();
    at(document.querySelector(".data__scroll")!, rect(0, 400, 100, 200));
    at(document.documentElement, rect(0, 400, 0, 600));
    const first = chips()[0];
    const header = at(first.closest("th")!, rect(44, 120, 100, 136));
    drawn(card(first), 10, 20);
    fireEvent.click(first);
    expect(placed(card(first))).toEqual(["28px", "120px"]);
    header.mockReturnValue(rect(44, 120, 60, 96));
    fireEvent.scroll(document.querySelector(".data__scroll")!);
    expect(placed(card(first))).toEqual(["28px", "80px"]);
    header.mockReturnValue(rect(44, 120, 50, 86));
    fireEvent.scroll(document.body);
    expect(placed(card(first))).toEqual(["28px", "70px"]);
    header.mockReturnValue(rect(44, 120, 160, 196));
    fireEvent.click(first);
    fireEvent.scroll(document.querySelector(".data__scroll")!);
    expect(placed(card(first))).toEqual(["28px", "70px"]);
  });

  it.each([
    ["past the start edge", rect(-90, -10, 100, 136)],
    ["past the end edge", rect(410, 500, 100, 136)],
    ["above the stage", rect(44, 120, -50, -14)],
    ["below the stage", rect(44, 120, 610, 646)],
  ])("leaves with its header when that scrolls %s, and returns with it", (_, away) => {
    show();
    at(document.querySelector(".data__scroll")!, rect(0, 400, 100, 200));
    at(document.documentElement, rect(0, 400, 0, 600));
    const first = chips()[0];
    const header = at(first.closest("th")!, rect(44, 120, 100, 136));
    fireEvent.click(first);
    expect(card(first).style.visibility).toBe("");
    header.mockReturnValue(away);
    fireEvent.scroll(document.querySelector(".data__scroll")!);
    expect(card(first).style.visibility).toBe("hidden");
    header.mockReturnValue(rect(44, 120, 100, 136));
    fireEvent.scroll(document.querySelector(".data__scroll")!);
    expect(card(first).style.visibility).toBe("");
  });

  it("is placed again when the table is drawn again under it", () => {
    const { rerender } = show();
    at(document.querySelector(".data__scroll")!, rect(0, 400, 100, 200));
    at(document.documentElement, rect(0, 400, 0, 600));
    const first = chips()[0];
    const header = at(first.closest("th")!, rect(44, 120, 100, 136));
    drawn(card(first));
    fireEvent.click(first);
    header.mockReturnValue(rect(44, 120, 150, 186));
    rerender(
      <I18nContext.Provider value={makeTranslator("en")}>
        <DataPreview info={info()} target="parquet" path="/d/orders.csv" />
      </I18nContext.Provider>,
    );
    expect(placed(card(first))).toEqual(["38px", "190px"]);
  });

  const caption = (stage: ReturnType<typeof rect>, line: ReturnType<typeof rect>) => {
    show("en", "parquet");
    const trigger = document.querySelector<HTMLElement>("[data-target-line]")!;
    at(document.querySelector(".data")!, rect(0, 400, stage.top, stage.bottom));
    at(document.documentElement, stage);
    const text = at(trigger.parentElement!, line);
    drawn(card(trigger));
    fireEvent.click(trigger);
    return { card: card(trigger), text };
  };

  it.each([
    ["above its line when the stage has room there", rect(0, 400, 100, 600), rect(100, 180, 300, 324), "206px"],
    ["under its line when the table above it is short", rect(0, 400, 100, 600), rect(100, 180, 190, 214), "218px"],
    ["whole inside the stage, over its line, when the stage has room on neither side", rect(0, 400, 80, 180), rect(100, 180, 110, 134), "86px"],
  ])("opens the caption's card %s", (_, stage, line, top) => {
    expect(placed(caption(stage, line).card)).toEqual(["94px", top]);
  });

  it.each([
    ["ltr", rect(100, 180, 300, 324), "94px", rect(300, 380, 300, 324), "176px"],
    ["rtl", rect(220, 300, 300, 324), "86px", rect(20, 100, 300, 324), "4px"],
  ])("keeps the caption's card inside its table at the end edge, also when the window changes size (%s)", (dir, clear, start, near, held) => {
    document.documentElement.dir = dir;
    const { card: open, text } = caption(rect(0, 400, 0, 600), clear);
    expect(placed(open)).toEqual([start, "206px"]);
    text.mockReturnValue(near);
    fireEvent(window, new Event("resize"));
    expect(placed(open)).toEqual([held, "206px"]);
    text.mockReturnValue(clear);
    fireEvent(window, new Event("resize"));
    expect(placed(open)).toEqual([start, "206px"]);
  });
});

describe("table chrome", () => {
  it("names the region after the file", () => {
    show();
    expect(document.querySelector(".data__scroll")!.getAttribute("aria-label")).toBe("Preview of orders.csv");
  });

  it("renders a missing value as the word null in monospace, with a spoken name", () => {
    show();
    const nulls = document.querySelectorAll(".data__null");
    expect(nulls).toHaveLength(1);
    expect(nulls[0].textContent).toBe("nullnull value");
    expect(nulls[0].firstElementChild!.getAttribute("aria-hidden")).toBe("true");
  });
});
