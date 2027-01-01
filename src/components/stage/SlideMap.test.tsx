import { cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LANGS, makeTranslator } from "../../i18n";
import { inspection } from "../../testing/inspection";
import { CHECKS, CODES } from "../../testing/locales";
import { deck } from "../../testing/stageFixtures";
import { slideMarks } from "../../stageMarks";
import { SLIDE_WINDOW_FROM, slideWindow } from "./SlideMap";
import { captionItems, showPreview } from "../../testing/stagePreview";

afterEach(cleanup);

const pptx = (over: Parameters<typeof deck>[0] = {}) => inspection({ format: "pptx", family: "presentation", presentation: deck(over) });
const cells = () => [...document.querySelectorAll<HTMLElement>(".slidemap__grid > li")];
const marked = () =>
  cells()
    .filter((cell) => cell.hasAttribute("data-mark"))
    .map((cell) => [Number(cell.querySelector("bdi")!.textContent), cell.dataset.mark, cell.querySelector("small")!.textContent!.trim()]);

describe("slide map", () => {
  it("draws one numbered cell per slide and marks exactly the six slides the deck reports", () => {
    showPreview(pptx(), { target: "png", name: "talk.pptx" });
    expect(cells().map((cell) => cell.querySelector("bdi")!.textContent)).toEqual(Array.from({ length: 24 }, (_, i) => String(i + 1)));
    expect(marked()).toEqual([
      [5, "unsupported", "Warning: Chart"],
      [6, "unsupported", "Warning: Chart"],
      [7, "hidden", "Hidden"],
      [9, "unsupported", "Warning: SmartArt"],
      [12, "unsupported", "Warning: Chart"],
      [23, "hidden", "Hidden"],
    ]);
    expect(cells().filter((cell) => !cell.hasAttribute("data-mark")).every((cell) => cell.querySelector("small") === null)).toBe(true);
  });

  it("marks with an icon and words, never colour alone, in every language", () => {
    for (const { code } of LANGS) {
      showPreview(pptx(), { target: "png", lang: code });
      for (const cell of cells().filter((cell) => cell.dataset.mark === "unsupported")) {
        expect(cell.querySelector(".icon--warning[aria-hidden=true] + bdi")).not.toBeNull();
        expect(cell.querySelector("small")!.textContent!.trim()).not.toBe("");
      }
      for (const cell of cells().filter((cell) => cell.dataset.mark === "hidden")) {
        expect(cell.querySelector(".icon--warning")).toBeNull();
        expect(cell.querySelector("small")!.textContent!.trim()).not.toBe("");
      }
      cleanup();
    }
  });

  it("says Warning before the words of the slides that get a grey box, and of no other, in every language", () => {
    for (const { code } of LANGS) {
      showPreview(pptx(), { target: "png", lang: code });
      const warned = cells().filter((cell) => cell.querySelector("small > .visually-hidden:first-child")?.textContent === `${makeTranslator(code)("warningPrefix")} `);
      expect(warned.map((cell) => cell.querySelector("bdi")!.textContent), code).toEqual(["5", "6", "9", "12"]);
      cleanup();
    }
  });

  it("points to the marked slides by their mark, not by a colour", () => {
    for (const code of CODES) {
      const { warningColour, warningMark } = CHECKS[code].says;
      showPreview(pptx(), { target: "png", lang: code });
      expect(captionItems()[1]).not.toMatch(new RegExp(warningColour));
      expect(captionItems()[1]).toContain(warningMark);
      cleanup();
    }
  });

  it("gives every row of a deck the height its busiest slide needs", () => {
    const rowHeight = () => document.querySelector<HTMLElement>(".slidemap__grid")!.style.gridAutoRows;
    showPreview(pptx());
    expect(rowHeight()).toBe("52px");
    cleanup();
    showPreview(pptx({ hiddenSlides: [9], unsupported: [{ kind: "chart", count: 1, slides: [9] }, { kind: "smartart", count: 1, slides: [9] }] }));
    expect(rowHeight()).toBe("92px");
  });

  it("is a focusable region named after the file and holds no control", () => {
    showPreview(pptx(), { name: "talk.pptx" });
    const region = document.querySelector(".slidemap")!;
    expect(region.getAttribute("role")).toBe("region");
    expect(region.getAttribute("tabindex")).toBe("0");
    expect(region.getAttribute("aria-label")).toBe("Slides of talk.pptx");
    expect(document.querySelectorAll("button, a, input, select")).toHaveLength(0);
  });

  it("adds the grey-box item only for a target that draws slides and a deck with a marked slide", () => {
    const base = "Slides by number: Iqleb doesn’t draw slides before converting";
    for (const target of ["png", "jpg", "pdf"]) {
      showPreview(pptx(), { target });
      expect(captionItems(), target).toEqual([base, "the ones with a warning mark get a grey box"]);
      cleanup();
    }
    showPreview(pptx(), { target: "pptx" });
    expect(captionItems()).toEqual([base]);
    cleanup();
    showPreview(pptx({ unsupported: [], hiddenSlides: [3] }), { target: "png" });
    expect(captionItems()).toEqual([base]);
    cleanup();
    showPreview(pptx(), { target: "png", readBack: "file" });
    expect(captionItems()).toEqual([base]);
  });

  it("draws a window of cells above the limit and keeps each cell's place in the whole deck", () => {
    showPreview(pptx({ slides: SLIDE_WINDOW_FROM + 4500, unsupported: [], hiddenSlides: [] }));
    expect(cells().length).toBeGreaterThan(0);
    expect(cells().length).toBeLessThan(SLIDE_WINDOW_FROM);
    expect(cells()[0].getAttribute("aria-posinset")).toBe("1");
    expect(cells()[0].getAttribute("aria-setsize")).toBe("5000");
    cleanup();
    showPreview(pptx({ slides: SLIDE_WINDOW_FROM, unsupported: [], hiddenSlides: [] }));
    expect(cells()).toHaveLength(SLIDE_WINDOW_FROM);
    expect(cells()[0].hasAttribute("aria-setsize")).toBe(false);
  });

  it("counts the windowed columns from the grid's own width, not the padded scroll region's", () => {
    const widths = vi.spyOn(Element.prototype, "clientWidth", "get").mockImplementation(function (this: Element) {
      return this.classList.contains("slidemap") ? 824 : this.classList.contains("slidemap__grid") ? 796 : 0;
    });
    try {
      showPreview(pptx({ slides: SLIDE_WINDOW_FROM + 4500, unsupported: [], hiddenSlides: [] }));
      expect(document.querySelector(".slidemap__grid")!.getAttribute("style")).toContain("repeat(7,");
    } finally {
      widths.mockRestore();
    }
  });
});

describe("slide marks", () => {
  it("joins the kinds of one slide and keeps Hidden beside them", () => {
    const marks = slideMarks(
      deck({ hiddenSlides: [2], unsupported: [{ kind: "chart", count: 1, slides: [2] }, { kind: "smartart", count: 1, slides: [2, 4] }] }),
    );
    expect([...marks]).toEqual([
      [2, { words: new Set(["slideChart", "slideSmartArt", "slideHidden"]), boxed: true }],
      [4, { words: new Set(["slideSmartArt"]), boxed: true }],
    ]);
  });
});

describe("slide window", () => {
  it.each([60, 100])("covers whole rows of %i px around the view and accounts for every row above and below", (row) => {
    const shown = slideWindow(5000, row, { columns: 8, top: 6000, height: 600 });
    expect((shown.first - 1) % 8).toBe(0);
    expect(shown.first).toBeLessThanOrEqual(8 * (6000 / row) + 1);
    expect(shown.last).toBeGreaterThanOrEqual(8 * (6600 / row));
    expect(shown.before).toBe(((shown.first - 1) / 8) * row);
    expect(shown.after).toBe(((5000 - shown.last) / 8) * row);
  });

  it("ends at the last slide and starts at the first", () => {
    expect(slideWindow(1000, 60, { columns: 8, top: 0, height: 600 }).first).toBe(1);
    expect(slideWindow(1000, 60, { columns: 8, top: 0, height: 600 }).before).toBe(0);
    const end = slideWindow(1000, 60, { columns: 8, top: 1_000_000, height: 600 });
    expect(end.last).toBe(1000);
    expect(end.after).toBe(0);
    expect(slideWindow(1001, 60, { columns: 8, top: 1_000_000, height: 600 }).last).toBe(1001);
    expect(slideWindow(10, 60, { columns: 0, top: 0, height: 600 })).toMatchObject({ first: 1, last: 10 });
  });
});
