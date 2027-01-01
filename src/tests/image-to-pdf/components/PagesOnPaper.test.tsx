import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { PagesOnPaper, pageLabel, paperScale } from "../../../components/stage/PagesOnPaper";
import { makeTranslator, type Lang } from "../../../i18n";
import { COMMAND_IMAGE_THUMBNAIL, type PdfPagePlacement, type PdfPagePlan } from "../../../ipc.generated";
import { Stage } from "../../../testing/stagePanels";
import { placement } from "../../../testing/outlineFixtures";
import { captionItems } from "../../../testing/stagePreview";
import { FOUR_PAGES } from "../pagePlans";

type Watcher = { callback: IntersectionObserverCallback; root: Element | null; targets: Element[]; live: boolean };
const watchers: Watcher[] = [];
const waiting: ((bytes: ArrayBuffer) => void)[] = [];
const t = makeTranslator("en");

class Observed {
  private readonly watcher: Watcher;
  constructor(callback: IntersectionObserverCallback, options?: IntersectionObserverInit) {
    this.watcher = { callback, root: (options?.root as Element | null) ?? null, targets: [], live: true };
    watchers.push(this.watcher);
  }
  observe(target: Element) {
    this.watcher.targets.push(target);
  }
  disconnect() {
    this.watcher.live = false;
  }
}

function see(index: number, isIntersecting: boolean) {
  const watcher = watchers.filter((entry) => entry.live)[index];
  return act(async () => watcher.callback([{ isIntersecting } as IntersectionObserverEntry], {} as IntersectionObserver));
}
const asked = () => invoke.mock.calls.filter(([command]) => command === COMMAND_IMAGE_THUMBNAIL).map(([, args]) => args);
const settle = () => act(async () => waiting.splice(0).forEach((resolve) => resolve(new ArrayBuffer(0))));

beforeEach(() => {
  watchers.length = 0;
  invoke.mockReset();
  invoke.mockImplementation(() => new Promise((resolve) => waiting.push(resolve)));
  vi.stubGlobal("IntersectionObserver", Observed);
});
afterEach(async () => {
  await settle();
  cleanup();
  vi.unstubAllGlobals();
});

function show(plan: PdfPagePlan, over: { original?: boolean; marginMm?: number; marginShown?: boolean; lang?: Lang } = {}) {
  return render(
    <Stage lang={over.lang}>
      <PagesOnPaper
        path="/d/scan.tiff"
        name="scan.tiff"
        plan={plan}
        original={over.original ?? false}
        marginMm={over.marginMm ?? 0}
        marginShown={over.marginShown ?? false}
      />
    </Stage>,
  );
}
const papers = () => [...document.querySelectorAll<HTMLElement>(".paper")];
const size = (paper: HTMLElement, name: string) => Number.parseFloat(paper.style.getPropertyValue(name));
const labels = () => [...document.querySelectorAll(".paperpages figcaption")].map((caption) => [...caption.children].map((part) => part.textContent));

describe("pages on paper", () => {
  it("draws every planned page as paper in the engine's own proportions, with the picture where the engine put it", () => {
    show(FOUR_PAGES);
    const scale = paperScale(FOUR_PAGES.pages);
    expect(papers()).toHaveLength(4);
    papers().forEach((paper, index) => {
      const page = FOUR_PAGES.pages[index];
      expect(size(paper, "--paper-w") / size(paper, "--paper-h")).toBeCloseTo(page.pageWidthPt / page.pageHeightPt, 2);
      expect(size(paper, "--pic-w") / size(paper, "--pic-h")).toBeCloseTo(page.imageWidthPt / page.imageHeightPt, 2);
      expect(size(paper, "--pic-x")).toBeCloseTo(page.imageXPt * scale, 1);
      expect(size(paper, "--pic-y")).toBeCloseTo((page.pageHeightPt - page.imageYPt - page.imageHeightPt) * scale, 1);
      expect(size(paper, "--pic-w") / size(paper, "--paper-w")).toBeCloseTo(page.imageWidthPt / page.pageWidthPt, 2);
      expect(paper.getAttribute("dir")).toBe("ltr");
    });
    expect(size(papers()[2], "--paper-w")).toBeGreaterThan(size(papers()[2], "--paper-h"));
    expect(papers().map((paper) => [size(paper, "--paper-w"), size(paper, "--paper-h")].map(Math.round))).toEqual([
      [189, 267],
      [189, 267],
      [267, 189],
      [189, 267],
    ]);
  });

  it("labels each page from the engine's scale and placement", () => {
    show(FOUR_PAGES);
    expect(labels()).toEqual([
      ["Page 1", "Scaled to 44%"],
      ["Page 2", "Fills the page"],
      ["Page 3", "Scaled to 99%"],
      ["Page 4", "Its own size"],
    ]);
  });

  it("calls a page that keeps the picture's own size by that name, whatever the scale says of a filled page", () => {
    const own = placement({ pageWidthPt: 300, pageHeightPt: 200, imageWidthPt: 300, imageHeightPt: 200, scale: 1 });
    expect(pageLabel(own, true, t)).toBe("Its own size");
    expect(pageLabel(own, false, t)).toBe("Fills the page");
    expect(pageLabel({ ...own, scale: 0.999 }, false, t)).toBe("Scaled to 99%");
    expect(pageLabel({ ...own, scale: 0.004 }, false, t)).toBe("Scaled to 1%");
    const wide = placement({ pageWidthPt: 300, pageHeightPt: 400, marginPt: 0, imageWidthPt: 300, imageHeightPt: 200, scale: 1 });
    expect(pageLabel(wide, false, t)).toBe("Fills the page");
  });

  it("asks for each page's own frame while it is in view, and names each picture by its page", async () => {
    show(FOUR_PAGES);
    expect(asked()).toEqual([]);
    for (const index of [0, 1, 2, 3]) await see(index, true);
    expect(asked()).toEqual([
      { path: "/d/scan.tiff", frame: 0 },
      { path: "/d/scan.tiff", frame: 1 },
      { path: "/d/scan.tiff", frame: 2 },
      { path: "/d/scan.tiff", frame: 3 },
    ]);
    expect([...document.querySelectorAll("canvas")].map((canvas) => canvas.getAttribute("aria-label"))).toEqual([
      "Page 1 of scan.tiff",
      "Page 2 of scan.tiff",
      "Page 3 of scan.tiff",
      "Page 4 of scan.tiff",
    ]);
    expect(watchers.every((watcher) => watcher.root === document.querySelector(".paperpages"))).toBe(true);
  });

  it("holds at most four requests at once and drops the one for a page scrolled out before its turn", async () => {
    const pages = Array.from({ length: 6 }, (_, frame) => placement({ frame }));
    show({ pages, totalPages: 6 });
    for (const index of [0, 1, 2, 3, 4, 5]) await see(index, true);
    expect(asked().map((args) => (args as { frame: number }).frame)).toEqual([0, 1, 2, 3]);
    await see(4, false);
    await settle();
    expect(asked().map((args) => (args as { frame: number }).frame)).toEqual([0, 1, 2, 3, 5]);
  });

  it("draws the dashed margin line and says what it is only while it is asked for and there is a margin", () => {
    const view = show(FOUR_PAGES, { marginMm: 20 });
    expect(document.querySelector(".paper__margin")).toBeNull();
    expect(captionItems()).toEqual(["Every page as it will sit in the PDF"]);
    view.unmount();
    show(FOUR_PAGES, { marginMm: 20, marginShown: true });
    expect(document.querySelectorAll(".paper__margin")).toHaveLength(4);
    expect(size(papers()[0], "--paper-margin")).toBeCloseTo(FOUR_PAGES.pages[0].marginPt * paperScale(FOUR_PAGES.pages), 1);
    expect(captionItems()).toEqual(["Every page as it will sit in the PDF", "the dashed line is the 20 mm margin"]);
    cleanup();
    show({ ...FOUR_PAGES, pages: FOUR_PAGES.pages.map((page) => ({ ...page, marginPt: 0 })) }, { marginMm: 0, marginShown: true });
    expect(document.querySelector(".paper__margin")).toBeNull();
    expect(captionItems()).toEqual(["Every page as it will sit in the PDF"]);
  });

  it("says how many of the pages are drawn when the engine planned only the first ones", () => {
    const pages: PdfPagePlacement[] = Array.from({ length: 3 }, (_, frame) => placement({ frame }));
    show({ pages, totalPages: 120, truncated: true });
    expect(captionItems()).toEqual(["Every page as it will sit in the PDF", "First 3 of 120 pages"]);
  });

  it("is one named region the keyboard can reach, and draws nothing for a plan with no page", () => {
    show(FOUR_PAGES);
    expect(screen.getByRole("region", { name: "Pages of scan.tiff on paper" }).tabIndex).toBe(0);
    cleanup();
    show({ pages: [], totalPages: 0 });
    expect(document.querySelector(".paperpages")).toBeNull();
    expect(captionItems()).toEqual([]);
  });

  it("is worded in Arabic and keeps the paper left to right", () => {
    show(FOUR_PAGES, { lang: "ar", marginMm: 20, marginShown: true });
    expect(document.body.textContent).not.toMatch(/Page 1|Scaled|Fills|Every page|dashed/);
    expect(papers().every((paper) => paper.getAttribute("dir") === "ltr")).toBe(true);
  });
});
