import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(null) }));

import { makeTranslator } from "../../i18n";
import type { DesktopInspection } from "../../ipc.generated";
import { inspection } from "../../testing/inspection";
import { notesDocx, reportPdf } from "../../testing/outlineFixtures";
import { FAMILY_FIXTURES, captions, collection, deck } from "../../testing/stageFixtures";
import { readyPhase, tableStage } from "../../testing/tableViews";
import { RAIL_WINDOW_FROM, railWindow } from "./OutlineRail";

const t = makeTranslator("en");
const scrolled = vi.fn();

beforeEach(() => {
  Element.prototype.scrollIntoView = function into(this: Element, options?: boolean | ScrollIntoViewOptions) {
    scrolled(this.getAttribute("data-outline-target"), options);
  };
});
afterEach(() => {
  cleanup();
  scrolled.mockClear();
});
afterAll(() => {
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
});

const open = (info: DesktopInspection, target = "pdf", path = "/d/file.bin") => {
  render(tableStage(readyPhase(info, path), { target }));
  fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
};
const rail = () => document.querySelector<HTMLElement>("nav[data-region=outline]")!;
const buttons = () => within(rail()).queryAllByRole("button");
const plain = () => [...rail().querySelectorAll("span.outline__row")];
const current = () => buttons().filter((row) => row.getAttribute("aria-current") === "true").map((row) => row.getAttribute("data-row"));
const marked = () => [...document.querySelectorAll(".filestage [data-outline-current]")].map((node) => node.getAttribute("data-outline-target"));
const stops = () => buttons().filter((row) => row.tabIndex === 0);
const collectionFile = inspection({ format: "ttc", family: "font", fileBytes: 2048, font: collection() });

describe("the outline rail's heading", () => {
  it.each([
    ["presentation", FAMILY_FIXTURES.presentation, "pdf", "Slides", "24"],
    ["video", FAMILY_FIXTURES.video, "mp4", "Streams", "3"],
    ["audio", FAMILY_FIXTURES.audio, "flac", "Streams", "1"],
    ["subtitle", FAMILY_FIXTURES.subtitle, "vtt", "Cues", "486"],
    ["archive", FAMILY_FIXTURES.archive, "tar", "Folders", "4"],
    ["font collection", collectionFile, "ttf", "Families", "4"],
    ["font", FAMILY_FIXTURES.font, "ttf", "The font", null],
    ["model", FAMILY_FIXTURES.model, "stl", "The model", null],
    ["PDF", reportPdf(), "docx", "Pages", "5"],
    ["DOCX", notesDocx(), "pdf", "Outline", "5"],
  ] as const)("names the rail and counts its rows for a %s", (_family, info, target, name, count) => {
    open(info, target);
    expect(rail().getAttribute("aria-label")).toBe(name);
    const head = within(rail()).getByRole("heading", { level: 2 });
    expect(head.firstChild!.textContent).toBe(name);
    expect(head.querySelector(".outline__count")?.textContent ?? null).toBe(count);
    expect(screen.queryByRole("navigation", { name: t("conversions") })).toBeNull();
  });

  it("is not drawn while Inspect is closed", () => {
    render(tableStage(readyPhase(FAMILY_FIXTURES.video, "/d/clip.mov"), { target: "mp4" }));
    expect(document.querySelector("nav[data-region=outline]")).toBeNull();
  });
});

describe("a rail row that leads somewhere", () => {
  it.each([
    ["video", FAMILY_FIXTURES.video, "mp4", 2, "row-2"],
    ["archive", FAMILY_FIXTURES.archive, "tar", 1, "row-1"],
    ["font collection", collectionFile, "ttf", 3, "row-3"],
    ["presentation", FAMILY_FIXTURES.presentation, "pdf", 8, "slide-9"],
    ["DOCX", notesDocx(), "pdf", 2, "item-3"],
  ] as const)("moves aria-current, marks its target and scrolls it into view: %s", (_family, info, target, row, mark) => {
    open(info, target);
    expect(current()).toEqual([]);
    expect(marked()).toEqual([]);
    fireEvent.click(buttons()[row]);
    expect(current()).toEqual([String(row)]);
    expect(marked()).toEqual([mark]);
    expect(scrolled.mock.calls).toEqual([[mark, { block: "nearest", inline: "nearest" }]]);
    fireEvent.click(buttons()[0]);
    expect(current()).toEqual(["0"]);
    expect(marked()).toHaveLength(1);
    expect(scrolled).toHaveBeenCalledTimes(2);
  });

  it("leads a PDF page to the text read from it, and leaves a page with none as a plain row", () => {
    open(reportPdf(), "docx");
    expect(buttons().map((row) => row.textContent)).toEqual(["Page 1, 1 table", "Page 2, Picture, the result changes this", "Page 3, 2 tables"]);
    expect(plain().map((row) => row.textContent)).toEqual(["Page 4", "Page 5"]);
    fireEvent.click(buttons()[2]);
    expect(marked()).toHaveLength(1);
    expect(document.querySelector("[data-outline-current]")!.textContent).toBe("Page 3");
  });

  it("leads a PDF page to its first table when the tables are what the preview holds", () => {
    open(reportPdf(), "csv");
    fireEvent.click(buttons()[1]);
    expect(marked()).toEqual(["table-1"]);
    expect(document.querySelectorAll("[data-outline-target^=table-]")).toHaveLength(3);
  });

  it("forgets the chosen row when Inspect closes", () => {
    open(FAMILY_FIXTURES.video, "mp4");
    fireEvent.click(buttons()[1]);
    fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
    expect(marked()).toEqual([]);
  });
});

describe("a rail row whose text is cut", () => {
  const cut = (el: HTMLElement) => el.matches(".outline__name, .outline__note") && /2 tables|جدولان|Page 5/.test(el.textContent ?? "");
  const tip = () => document.querySelector(".tooltip")?.textContent ?? null;
  beforeEach(() => {
    vi.useFakeTimers();
    vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockImplementation(function (this: HTMLElement) {
      return cut(this) ? 150 : 100;
    });
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(100);
  });
  afterEach(() => {
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  it("shows its full name and note in a tooltip on hover and on keyboard focus, with no title", () => {
    open(reportPdf(), "docx");
    fireEvent.mouseEnter(buttons()[2]);
    act(() => void vi.advanceTimersByTime(300));
    expect(tip()).toBe("Page 3 · 2 tables");
    fireEvent.mouseLeave(buttons()[2]);
    act(() => void vi.advanceTimersByTime(300));
    expect(tip()).toBeNull();
    const row = buttons()[2];
    const matches = row.matches.bind(row);
    vi.spyOn(row, "matches").mockImplementation((selector) => selector === ":focus-visible" || matches(selector));
    act(() => row.focus());
    act(() => void vi.advanceTimersByTime(10));
    expect(tip()).toBe("Page 3 · 2 tables");
    act(() => row.blur());
    act(() => void vi.advanceTimersByTime(10));
    fireEvent.mouseEnter(plain()[1]);
    act(() => void vi.advanceTimersByTime(300));
    expect(tip()).toBe("Page 5");
    expect(rail().querySelectorAll("[title]")).toHaveLength(0);
  });

  it("keeps the name and the note apart in the Arabic tooltip", () => {
    render(tableStage(readyPhase(reportPdf(), "/d/file.bin"), { target: "docx" }, "ar"));
    fireEvent.click(screen.getByRole("button", { name: makeTranslator("ar")("inspect") }));
    const row = [...document.querySelectorAll<HTMLElement>("nav[data-region=outline] [data-row]")][2];
    fireEvent.mouseEnter(row);
    act(() => void vi.advanceTimersByTime(300));
    expect(tip()).toMatch(/^\u2068[^\u2069]+\u2069 · \u2068[^\u2069]+\u2069$/);
  });

  it("is a tab stop that shows its full name on keyboard focus, even when it leads nowhere", () => {
    open(reportPdf(), "docx");
    expect(plain().map((row) => row.getAttribute("tabindex"))).toEqual([null, "0"]);
    const row = plain()[1] as HTMLElement;
    const matches = row.matches.bind(row);
    vi.spyOn(row, "matches").mockImplementation((selector) => selector === ":focus-visible" || matches(selector));
    act(() => row.focus());
    act(() => void vi.advanceTimersByTime(10));
    expect(tip()).toBe("Page 5");
  });

  describe("measures again", () => {
    let narrow = false;
    let observers: (() => void)[] = [];
    beforeEach(() => {
      narrow = false;
      observers = [];
      vi.stubGlobal(
        "ResizeObserver",
        class {
          constructor(private callback: () => void) {}
          observe(node: Element) {
            if (node.matches(".outline__scroll")) observers.push(this.callback);
          }
          unobserve() {}
          disconnect() {}
        },
      );
      vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockImplementation(() => (narrow ? 150 : 100));
    });
    afterEach(() => {
      vi.unstubAllGlobals();
    });
    const hover = (row: Element) => {
      fireEvent.mouseEnter(row);
      act(() => void vi.advanceTimersByTime(300));
      const shown = tip();
      fireEvent.mouseLeave(row);
      act(() => void vi.advanceTimersByTime(300));
      return shown;
    };

    it.each([
      ["the window is resized", () => void fireEvent(window, new Event("resize"))],
      ["the list changes size", () => act(() => observers.forEach((callback) => callback()))],
      ["another row is chosen", () => void fireEvent.click(buttons()[2])],
    ])("when %s", (_when, change) => {
      open(reportPdf(), "docx");
      expect(hover(buttons()[0])).toBeNull();
      narrow = true;
      expect(hover(buttons()[0])).toBeNull();
      change();
      expect(hover(buttons()[0])).toBe("Page 1 · 1 table");
    });

    it("when a long list draws other rows", () => {
      const slides = RAIL_WINDOW_FROM * 2;
      open(inspection({ format: "pptx", family: "presentation", fileBytes: 2048, presentation: deck({ slides, hiddenSlides: [], unsupported: [] }) }), "pdf", "/d/long.pptx");
      narrow = true;
      buttons()[0].focus();
      fireEvent.keyDown(buttons()[0], { key: "End" });
      expect(hover(document.activeElement!)).toContain(String(slides));
    });
  });

  it("is cut in its note alone where the rows are numbered, never in a name the file gives", () => {
    const numbered = () => rail().querySelector(".outline__rows")!.hasAttribute("data-numbered");
    for (const [info, target] of [[FAMILY_FIXTURES.presentation, "pdf"], [reportPdf(), "docx"], [FAMILY_FIXTURES.video, "mp4"]] as const) {
      open(info, target);
      expect(numbered()).toBe(true);
      cleanup();
    }
    open(FAMILY_FIXTURES.archive, "tar");
    expect(numbered()).toBe(false);
  });

  it("has no tooltip for a row that fits", () => {
    open(reportPdf(), "docx");
    fireEvent.mouseEnter(buttons()[0]);
    act(() => void vi.advanceTimersByTime(300));
    expect(tip()).toBeNull();
  });
});

describe("a rail row that leads nowhere", () => {
  it("is text no key can reach: construct counts of a subtitle, with the ones the target drops marked", () => {
    const info = inspection({
      format: "ass",
      family: "subtitle",
      fileBytes: 2048,
      subtitle: captions({
        markup: [
          { key: "italic", label: "italic", count: 12 },
          { key: "position", label: "position", count: 3 },
        ],
      }),
    });
    open(info, "srt", "/d/film.ass");
    expect(buttons()).toEqual([]);
    expect(plain()).toHaveLength(2);
    expect(plain().every((row) => !row.hasAttribute("tabindex") && row.tagName === "SPAN")).toBe(true);
    expect(plain()[0].querySelector(".outline__note")!.textContent).toBe(", 12");
    expect(rail().querySelectorAll(".icon--warning[aria-hidden=true]").length).toBe(
      plain().filter((row) => row.textContent!.endsWith(t("outlineChanges"))).length,
    );
  });

  it("says a subtitle with no styling holds only text and times", () => {
    open(FAMILY_FIXTURES.subtitle, "vtt", "/d/film.srt");
    expect(rail().querySelector(".outline__foot")!.textContent).toBe("Only text and times");
    expect(rail().querySelector("ul")).toBeNull();
    expect(buttons()).toEqual([]);
  });

  it.each([
    ["font", FAMILY_FIXTURES.font, "ttf", [["Family", "Amiri"], ["Style", "Bold"], ["Outlines", "CFF"], ["Glyphs", "1,320"]]],
    ["model", FAMILY_FIXTURES.model, "stl", null],
  ] as const)("is a list of facts for a %s", (_family, info, target, pairs) => {
    open(info, target);
    const facts = [...rail().querySelectorAll("dl.outline__facts > div")].map((row) => [row.querySelector("dt")!.textContent, row.querySelector("dd")!.textContent]);
    expect(facts.length).toBeGreaterThan(0);
    if (pairs) expect(facts).toEqual(pairs);
    expect(buttons()).toEqual([]);
  });
});

describe("the outline rail's keys", () => {
  it("keeps one tab stop and moves focus with the arrows, Home and End without choosing", () => {
    open(FAMILY_FIXTURES.archive, "tar");
    expect(stops()).toEqual([buttons()[0]]);
    buttons()[0].focus();
    fireEvent.keyDown(buttons()[0], { key: "ArrowDown" });
    expect(document.activeElement).toBe(buttons()[1]);
    fireEvent.keyDown(buttons()[1], { key: "End" });
    expect(document.activeElement).toBe(buttons()[3]);
    fireEvent.keyDown(buttons()[3], { key: "ArrowDown" });
    expect(document.activeElement).toBe(buttons()[3]);
    fireEvent.keyDown(buttons()[3], { key: "Home" });
    expect(document.activeElement).toBe(buttons()[0]);
    fireEvent.keyDown(buttons()[0], { key: "ArrowUp" });
    expect(document.activeElement).toBe(buttons()[0]);
    expect(current()).toEqual([]);
    act(() => buttons()[2].focus());
    fireEvent.click(buttons()[2]);
    expect(stops()).toEqual([buttons()[2]]);
  });

  it("makes the row with the focus the tab stop, so one Shift+Tab leaves the outline, and gives it back to the chosen row", () => {
    open(FAMILY_FIXTURES.archive, "tar");
    fireEvent.click(buttons()[1]);
    act(() => buttons()[1].focus());
    fireEvent.keyDown(buttons()[1], { key: "End" });
    expect(stops()).toEqual([buttons()[3]]);
    act(() => buttons()[3].blur());
    expect(stops()).toEqual([buttons()[1]]);
  });

  it("leaves an arrow pressed with Control, Alt or Meta to other keys", () => {
    open(FAMILY_FIXTURES.archive, "tar");
    buttons()[0].focus();
    for (const modifier of ["ctrlKey", "altKey", "metaKey"]) {
      fireEvent.keyDown(buttons()[0], { key: "ArrowDown", [modifier]: true });
      expect(document.activeElement, modifier).toBe(buttons()[0]);
    }
  });

  it("steps over the pages that lead nowhere", () => {
    open(reportPdf({}, [{ kind: "paragraph", text: "One", level: null, page: 1 }, { kind: "paragraph", text: "Four", level: null, page: 4 }]), "docx");
    expect(buttons().map((row) => row.getAttribute("data-row"))).toEqual(["0", "3"]);
    buttons()[0].focus();
    fireEvent.keyDown(buttons()[0], { key: "ArrowDown" });
    expect(document.activeElement).toBe(buttons()[1]);
  });
});

describe("a long outline", () => {
  const slides = RAIL_WINDOW_FROM * 2;
  const long = inspection({ format: "pptx", family: "presentation", fileBytes: 2048, presentation: deck({ slides, hiddenSlides: [], unsupported: [] }) });

  it("draws only the rows near the view and still says how many there are", () => {
    open(long, "pdf", "/d/long.pptx");
    expect(within(rail()).getByRole("heading", { level: 2 }).textContent).toBe(`Slides${slides}`);
    expect(buttons().length).toBeLessThan(60);
    const first = rail().querySelector("li")!;
    expect(first.getAttribute("aria-posinset")).toBe("1");
    expect(first.getAttribute("aria-setsize")).toBe(String(slides));
  });

  it("scrolls around the list, which could not be lower than the padding that stands for its undrawn rows", () => {
    open(long, "pdf", "/d/long.pptx");
    const rows = rail().querySelector("ul")!;
    expect(rows.style.paddingBlock).toBe(`0px ${(slides - rows.children.length) * 34 + 8}px`);
    expect(rows.parentElement!.className).toBe("outline__scroll");
  });

  it("reaches the last row with End and draws it", () => {
    open(long, "pdf", "/d/long.pptx");
    buttons()[0].focus();
    fireEvent.keyDown(buttons()[0], { key: "End" });
    expect((document.activeElement as HTMLElement).dataset.row).toBe(String(slides - 1));
    expect(rail().querySelector(`[data-row="0"]`)).toBeNull();
  });

  it("keeps the focus in the list when the row that has it is scrolled out of the drawn ones", () => {
    open(long, "pdf", "/d/long.pptx");
    const list = rail().querySelector<HTMLElement>(".outline__scroll")!;
    buttons()[3].focus();
    for (const top of [34, 34 * 200]) {
      list.scrollTop = top;
      fireEvent.scroll(list);
      expect((document.activeElement as HTMLElement).dataset.row).toBe(top === 34 ? "3" : stops()[0].dataset.row);
    }
    expect(rail().querySelector('[data-row="3"]')).toBeNull();
  });

  describe("with no row near the view that leads somewhere", () => {
    const pagesWithText = (from: number, to: number) =>
      reportPdf({ pages: 501 }, Array.from({ length: to - from + 1 }, (_, at) => ({ kind: "paragraph", text: "Text", level: null, page: from + at })));
    const scrollTo = (row: number) => {
      const list = rail().querySelector<HTMLElement>(".outline__scroll")!;
      list.scrollTop = 34 * row;
      fireEvent.scroll(list);
    };
    const placed = () => {
      const list = rail().querySelector("ul")!;
      const [before, after] = list.style.paddingBlock.split(" ").map(parseFloat);
      let top = before;
      for (const row of list.children) {
        const { marginBlockStart, marginBlockEnd } = (row as HTMLElement).style;
        top += parseFloat(marginBlockStart || "0");
        if (top !== (Number(row.getAttribute("aria-posinset")) - 1) * 34) return false;
        top += 34 + parseFloat(marginBlockEnd || "0");
      }
      return top + after === 501 * 34 + 8;
    };

    it.each([
      ["the last one above it", 1, 80, 300, "79", "78", "ArrowUp"],
      ["the next one below it", 400, 420, 0, "399", "400", "ArrowDown"],
    ])("keeps %s as the tab stop, drawn at its own place, and the keys go on from there", (_, from, to, row, stop, next, key) => {
      open(pagesWithText(from, to), "docx", "/d/scan.pdf");
      scrollTo(row);
      expect(stops().map((button) => button.dataset.row)).toEqual([stop]);
      expect(rail().querySelectorAll("li").length).toBeLessThan(60);
      expect(placed()).toBe(true);
      stops()[0].focus();
      fireEvent.keyDown(stops()[0], { key });
      expect((document.activeElement as HTMLElement).dataset.row).toBe(next);
      expect(placed()).toBe(true);
    });

    it("gives that row the focus of a row that is scrolled away", () => {
      open(pagesWithText(1, 80), "docx", "/d/scan.pdf");
      buttons()[3].focus();
      scrollTo(300);
      expect((document.activeElement as HTMLElement).dataset.row).toBe("79");
    });

    it("gives it to a row that leads somewhere, not to a cut text above that is a tab stop too", () => {
      vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(150);
      vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(100);
      open(reportPdf({ pages: 501 }, [11, 401].map((page) => ({ kind: "paragraph", text: "Text", level: null, page }))), "docx", "/d/scan.pdf");
      act(() => buttons()[0].focus());
      for (const row of [340, 371]) scrollTo(row);
      expect(plain()[0].getAttribute("tabindex")).toBe("0");
      expect((document.activeElement as HTMLElement).dataset.row).toBe("400");
      vi.restoreAllMocks();
    });

    it.each([
      ["a few rows", 125],
      ["further than the drawn rows reach", 300],
    ])("gives the focus of a cut text to a cut text that is drawn when the list scrolls %s, never to a far row, where an arrow key would throw the list", (_, row) => {
      vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(150);
      vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(100);
      open(pagesWithText(400, 400), "docx", "/d/scan.pdf");
      scrollTo(100);
      const text = rail().querySelector<HTMLElement>('[data-cut-row="105"]')!;
      act(() => text.focus());
      scrollTo(row);
      expect(text.isConnected).toBe(false);
      expect(plain()).toContain(document.activeElement);
      vi.restoreAllMocks();
    });

    it.each([
      ["to another control", true],
      ["to nothing", false],
    ])("leaves the focus alone that went %s after the list was scrolled, also when names are cut later", (_, taken) => {
      const width = vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(100);
      vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(100);
      open(pagesWithText(1, 501), "docx", "/d/scan.pdf");
      const elsewhere = document.body.appendChild(document.createElement("button"));
      act(() => buttons()[0].focus());
      fireEvent.keyDown(buttons()[0], { key: "End" });
      fireEvent.scroll(rail().querySelector(".outline__scroll")!);
      act(() => (taken ? elsewhere.focus() : (document.activeElement as HTMLElement).blur()));
      width.mockReturnValue(150);
      fireEvent(window, new Event("resize"));
      expect(document.activeElement).toBe(taken ? elsewhere : document.body);
      elsewhere.remove();
      vi.restoreAllMocks();
    });

    it("gives it to nothing when no text near the new place is cut", () => {
      const width = vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(150);
      vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(100);
      open(pagesWithText(400, 400), "docx", "/d/scan.pdf");
      scrollTo(100);
      act(() => rail().querySelector<HTMLElement>('[data-cut-row="105"]')!.focus());
      width.mockReturnValue(100);
      scrollTo(300);
      expect(rail().contains(document.activeElement)).toBe(false);
      vi.restoreAllMocks();
    });
  });

  it("keeps rows drawn above and below the view so a quick scroll shows no gap", () => {
    const shown = railWindow(1000, { top: 3400, height: 340 });
    expect(shown.first).toBeLessThan(100);
    expect(shown.last).toBeGreaterThan(110);
  });

  it("draws every row of an outline at the threshold", () => {
    open(inspection({ format: "pptx", family: "presentation", fileBytes: 2048, presentation: deck({ slides: RAIL_WINDOW_FROM, hiddenSlides: [], unsupported: [] }) }), "pdf");
    expect(buttons()).toHaveLength(RAIL_WINDOW_FROM);
    expect(rail().querySelector("li")!.hasAttribute("aria-posinset")).toBe(false);
  });
});
