import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ invoke: (_cmd: string, _args: unknown): Promise<unknown> => Promise.resolve(null) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args: unknown) => host.invoke(cmd, args) }));

import { PAGE_PLAN_DEBOUNCE_MS } from "../../hooks/usePdfPagePlan";
import { makeTranslator, type Lang } from "../../i18n";
import { COMMAND_IMAGE_THUMBNAIL, COMMAND_PLAN_PDF_PAGES, type DesktopInspection, type PdfPagePlan } from "../../ipc.generated";
import { inspection } from "../../testing/inspection";
import { PAGE_PLAN, notesDocx, reportPdf, scan } from "../../testing/outlineFixtures";
import { FAMILY_FIXTURES, sound } from "../../testing/stageFixtures";
import { captionItems, factPairs } from "../../testing/stagePreview";
import { readyPhase, tableStage } from "../../testing/tableViews";

const t = makeTranslator("en");
const plans: ((plan: PdfPagePlan) => void)[] = [];
const thumbnails: ((bytes: ArrayBuffer) => void)[] = [];

beforeEach(() => {
  plans.length = 0;
  host.invoke = (cmd) => {
    if (cmd === COMMAND_PLAN_PDF_PAGES) return new Promise((resolve) => plans.push(resolve));
    if (cmd === COMMAND_IMAGE_THUMBNAIL) return new Promise((resolve) => thumbnails.push(resolve));
    return Promise.resolve(null);
  };
});
afterEach(async () => {
  await act(async () => thumbnails.splice(0).forEach((resolve) => resolve(new ArrayBuffer(0))));
  cleanup();
  vi.useRealTimers();
  document.documentElement.removeAttribute("dir");
});

const TAGS = [{ field: "title", value: "Night Drive" }];
const tagged = inspection({ format: "flac", family: "audio", fileBytes: 2048, audio: sound({ container: "FLAC", tags: TAGS }) });
const inspect = (lang: Lang = "en") => screen.getByRole("button", { name: makeTranslator(lang)("inspect") });
const open = (info: DesktopInspection, target: string, path = "/d/file.bin", lang: Lang = "en") => {
  render(tableStage(readyPhase(info, path), { target }, lang));
  fireEvent.click(inspect(lang));
};
const bar = () => document.querySelector<HTMLElement>(".viewbar");
const radios = () => (bar() ? within(bar()!).queryAllByRole("radio") : []);
const labels = () => radios().map((radio) => radio.textContent);
const checked = () => radios().filter((radio) => radio.getAttribute("aria-checked") === "true").map((radio) => radio.textContent);
const railButtons = () => within(document.querySelector<HTMLElement>("nav[data-region=outline]")!).queryAllByRole("button");

async function openPaper(plan: PdfPagePlan = PAGE_PLAN) {
  vi.useFakeTimers();
  render(tableStage(readyPhase(scan, "/d/scan.tiff"), { target: "pdf", allFrames: true }));
  await act(async () => vi.advanceTimersByTime(PAGE_PLAN_DEBOUNCE_MS));
  await act(async () => plans[0](plan));
  fireEvent.click(inspect());
}

describe("the view switch of a family", () => {
  it.each([
    ["PDF", reportPdf(), "docx", ["Result", "Structure"]],
    ["DOCX", notesDocx(), "pdf", ["Result", "Structure"]],
    ["audio with tags", tagged, "mp3", ["Streams", "Tags"]],
  ] as const)("offers the views a %s has and says nothing here changes the file", (_family, info, target, views) => {
    open(info, target);
    expect(labels()).toEqual(views);
    expect(checked()).toEqual([views[0]]);
    expect(within(bar()!).getByRole("radiogroup").getAttribute("aria-label")).toBe(t("viewLabel"));
    expect(bar()!.querySelector(".viewbar__status")!.textContent).toBe("Nothing here changes the file");
  });

  it.each([
    ["WAV without tags", FAMILY_FIXTURES.audio, "flac"],
    ["video", FAMILY_FIXTURES.video, "mp4"],
    ["presentation", FAMILY_FIXTURES.presentation, "pdf"],
    ["subtitle", FAMILY_FIXTURES.subtitle, "vtt"],
    ["archive", FAMILY_FIXTURES.archive, "tar"],
    ["font", FAMILY_FIXTURES.font, "ttf"],
    ["model", FAMILY_FIXTURES.model, "stl"],
    ["document with nothing counted", inspection({ ...notesDocx(), document: { ...notesDocx().document!, headings: 0, paragraphs: 0, tables: 0, images: 0 } }), "pdf"],
  ] as const)("draws no switch for a family with one view: %s", (_family, info, target) => {
    open(info, target);
    expect(bar()).toBeNull();
    expect(screen.queryByText("Tags")).toBeNull();
  });

  it("is not drawn while Inspect is closed", () => {
    render(tableStage(readyPhase(tagged, "/d/song.flac"), { target: "mp3" }));
    expect(bar()).toBeNull();
  });
});

describe("Structure", () => {
  it("replaces the reading view with what the engine counted in a PDF, and never counts headings or paragraphs", () => {
    open(reportPdf(), "docx", "/d/report.pdf");
    expect(document.querySelector(".document-preview, .reading")).not.toBeNull();
    fireEvent.click(screen.getByRole("radio", { name: "Structure" }));
    expect(factPairs()).toEqual([
      ["Pages", "5"],
      ["Tables", "3, on pages 1 and 3"],
      ["Pictures", "4, counted, not shown"],
      ["Scanned pages", "1, on page 2"],
    ]);
    expect(factPairs().map(([label]) => label)).not.toContain("Headings");
    expect(factPairs().map(([label]) => label)).not.toContain("Paragraphs");
    expect(captionItems()).toEqual(["What was read from the file"]);
    expect(document.querySelector("[data-outline-target]")).toBeNull();
    expect(railButtons()).toEqual([]);
    fireEvent.click(screen.getByRole("radio", { name: "Result" }));
    expect(document.querySelector("[data-outline-target]")).not.toBeNull();
    expect(railButtons().length).toBeGreaterThan(0);
  });

  it("counts the headings and paragraphs of a DOCX", () => {
    open(notesDocx(), "pdf", "/d/notes.docx");
    fireEvent.click(screen.getByRole("radio", { name: "Structure" }));
    expect(factPairs()).toEqual([
      ["Headings", "9"],
      ["Paragraphs", "64"],
      ["Tables", "1"],
      ["Pictures", "2, counted, not shown"],
    ]);
  });
});

describe("Tags", () => {
  it("shows the tags alone, and Streams the stream alone", () => {
    open(tagged, "mp3", "/d/song.flac");
    expect(document.querySelector(".factlist")).not.toBeNull();
    expect(document.querySelector(".kvfacts")).toBeNull();
    expect(railButtons()).toHaveLength(1);
    fireEvent.click(screen.getByRole("radio", { name: "Tags" }));
    expect(document.querySelector(".factlist")).toBeNull();
    expect(factPairs()).toEqual([["Title", "Night Drive"]]);
    expect(railButtons()).toEqual([]);
  });
});

describe("One page", () => {
  it("draws the page chosen in the rail larger, and the first when none is chosen", async () => {
    await openPaper();
    expect(labels()).toEqual(["All pages", "One page"]);
    expect(document.querySelectorAll(".paper")).toHaveLength(4);
    const small = document.querySelector<HTMLElement>(".paper")!.style.cssText;
    fireEvent.click(screen.getByRole("radio", { name: "One page" }));
    expect(document.querySelectorAll(".paper")).toHaveLength(1);
    expect(document.querySelector(".paperpages")!.hasAttribute("data-one-page")).toBe(true);
    expect(document.querySelector(".paper")!.closest("[data-outline-target]")!.getAttribute("data-outline-target")).toBe("page-1");
    expect(document.querySelector<HTMLElement>(".paper")!.style.cssText).not.toBe(small);
    expect(captionItems()[0]).toBe("One page, larger");
    fireEvent.click(railButtons()[2]);
    expect(document.querySelectorAll(".paper")).toHaveLength(1);
    expect(document.querySelector("[data-outline-current]")!.getAttribute("data-outline-target")).toBe("page-3");
    fireEvent.click(screen.getByRole("radio", { name: "All pages" }));
    expect(document.querySelectorAll(".paper")).toHaveLength(4);
    expect(document.querySelector("[data-outline-current]")!.getAttribute("data-outline-target")).toBe("page-3");
  });

  it("starts at the page's own edge, also after the row of all pages was scrolled sideways", async () => {
    await openPaper();
    const pages = document.querySelector(".paperpages")!;
    for (const view of ["One page", "All pages"]) {
      pages.scrollLeft = 142;
      fireEvent.click(screen.getByRole("radio", { name: view }));
      expect(document.querySelector(".paperpages")).toBe(pages);
      expect(pages.scrollLeft, view).toBe(0);
    }
  });

  it("names each page in the rail by how its picture sits", async () => {
    await openPaper();
    expect(railButtons().map((row) => row.textContent)).toEqual(["Page 1, Scaled to 44%", "Page 2, Its own size", "Page 3, Landscape", "Page 4, Its own size"]);
  });

  it("is not offered for a single page", async () => {
    await openPaper({ totalPages: 1, pages: [PAGE_PLAN.pages[0]] });
    expect(railButtons()).toHaveLength(1);
  });
});

describe("the view switch's keys", () => {
  it.each([
    ["en", "ltr", "ArrowRight", "ArrowLeft"],
    ["ar", "rtl", "ArrowLeft", "ArrowRight"],
  ] as const)("move and select with the arrows, Home and End in %s", (lang, dir, forward, back) => {
    document.documentElement.setAttribute("dir", dir);
    open(reportPdf(), "docx", "/d/report.pdf", lang);
    const [first, second] = radios();
    expect([first.tabIndex, second.tabIndex]).toEqual([0, -1]);
    first.focus();
    fireEvent.keyDown(first, { key: forward });
    expect(document.activeElement).toBe(second);
    expect(second.getAttribute("aria-checked")).toBe("true");
    expect(document.querySelector("dl.kv")).not.toBeNull();
    fireEvent.keyDown(second, { key: back });
    expect(document.activeElement).toBe(first);
    expect(first.getAttribute("aria-checked")).toBe("true");
    fireEvent.keyDown(first, { key: "End" });
    expect(document.activeElement).toBe(second);
    expect(second.getAttribute("aria-checked")).toBe("true");
    fireEvent.keyDown(second, { key: "Home" });
    expect(document.activeElement).toBe(first);
    expect(first.getAttribute("aria-checked")).toBe("true");
  });

  it("gives focus back to the Inspect button on Escape", () => {
    open(reportPdf(), "docx", "/d/report.pdf");
    radios()[1].focus();
    fireEvent.keyDown(radios()[1], { key: "Escape" });
    expect(document.activeElement).toBe(inspect());
  });
});
