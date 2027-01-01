import { describe, expect, it } from "vitest";
import { makeTranslator, type Lang } from "../../i18n";
import { inspection } from "../../testing/inspection";
import { PAGE_PLAN, notesDocx, rasterized, reportPdf, scan } from "../../testing/outlineFixtures";
import { FAMILY_FIXTURES, sound } from "../../testing/stageFixtures";
import { familyViews, heldBy, structureRows } from "./views";

const t = makeTranslator("en");
const pairs = (info: Parameters<typeof structureRows>[0], lang: Lang = "en") =>
  structureRows(info, makeTranslator(lang)).map((row) => `${row.label}: ${row.value}`);
const tagged = inspection({ format: "flac", family: "audio", audio: sound({ tags: [{ field: "title", value: "Night Drive" }], tagCount: 1 }) });

describe("Structure, the facts read from a document", () => {
  it("lists the pages, the tables with their pages, the pictures and the scanned pages of a PDF", () => {
    expect(pairs(reportPdf())).toEqual(["Pages: 5", "Tables: 3, on pages 1 and 3", "Pictures: 4, counted, not shown", "Scanned pages: 1, on page 2"]);
  });

  it("names one page in the singular", () => {
    const info = reportPdf({ tables: 1, pdfTables: [reportPdf().pdf!.pdfTables![0]] });
    expect(pairs(info)[1]).toBe("Tables: 1, on page 1");
  });

  it("never gives a PDF headings or paragraphs, even beside a document inspection", () => {
    const labels = structureRows({ ...reportPdf(), document: notesDocx().document }, t).map((row) => row.label);
    expect(labels).toEqual(["Pages", "Tables", "Pictures", "Scanned pages"]);
  });

  it("lists only the rows whose fact the inspection holds", () => {
    expect(pairs(reportPdf({ tables: 0, pdfTables: [], images: 0, imageFallbackPages: 0, diagnostics: [] }, []))).toEqual(["Pages: 5"]);
    expect(pairs(notesDocx())).toEqual(["Headings: 9", "Paragraphs: 64", "Tables: 1", "Pictures: 2, counted, not shown"]);
    expect(pairs(notesDocx({ document: { ...notesDocx().document!, headings: 0, tables: 0, images: 0 } }))).toEqual(["Paragraphs: 64"]);
    expect(pairs(notesDocx({ document: null }))).toEqual([]);
    expect(pairs(FAMILY_FIXTURES.audio)).toEqual([]);
  });

  it("gives the count alone when the pages of the tables or of the scans are not all known", () => {
    expect(pairs(reportPdf({ tables: 9 }))[1]).toBe("Tables: 9");
    expect(pairs(reportPdf({ imageFallbackPages: 3 })).at(-1)).toBe("Scanned pages: 3");
  });

  it("counts the scanned pages before it names them, so a number is never read as the count", () => {
    expect(pairs(reportPdf({ imageFallbackPages: 2, diagnostics: [rasterized(2), rasterized(4)] })).at(-1)).toBe("Scanned pages: 2, on pages 2 and 4");
  });

  it("writes the numbers in the digits of the language", () => {
    expect(pairs(reportPdf(), "ar")[0]).toMatch(/٥|5/);
    expect(pairs(reportPdf(), "fr")[1]).toContain("aux pages 1 et 3");
    expect(pairs(reportPdf(), "es")[1]).toContain("en las páginas 1 y 3");
  });
});

describe("the views a family has in its present state", () => {
  it("gives a document Result and Structure only when Structure has a row", () => {
    expect(familyViews("document", reportPdf(), null, t)).toEqual(["result", "structure"]);
    expect(familyViews("document", notesDocx(), null, t)).toEqual(["result", "structure"]);
    expect(familyViews("document", notesDocx({ document: null }), null, t)).toEqual([]);
  });

  it("gives a picture going to PDF All pages and One page only when the plan has more than one page", () => {
    expect(familyViews("paper", scan, PAGE_PLAN, t)).toEqual(["allPages", "onePage"]);
    expect(familyViews("paper", scan, { ...PAGE_PLAN, pages: PAGE_PLAN.pages.slice(0, 1) }, t)).toEqual([]);
    expect(familyViews("paper", scan, null, t)).toEqual([]);
  });

  it("gives a sound file Streams and Tags only when the file has tags or cover art", () => {
    expect(familyViews("preview", tagged, null, t)).toEqual(["streams", "tags"]);
    expect(familyViews("preview", inspection({ format: "flac", family: "audio", audio: sound({ coverBytes: 4800 }) }), null, t)).toEqual(["streams", "tags"]);
    expect(familyViews("preview", FAMILY_FIXTURES.audio, null, t)).toEqual([]);
    expect(familyViews("preview", inspection({ format: "wav", family: "audio", audio: sound({ tags: [] }) }), null, t)).toEqual([]);
  });

  it("gives a film no Tags view, even when its sound carries tags", () => {
    const film = { ...FAMILY_FIXTURES.video, audio: tagged.audio };
    expect(familyViews("preview", film, null, t)).toEqual([]);
  });

  it("gives every other family one view, so no switch", () => {
    for (const family of ["presentation", "video", "subtitle", "archive", "font", "model", "tabular", "image"]) {
      expect(familyViews("preview", FAMILY_FIXTURES[family], null, t), family).toEqual([]);
    }
    expect(familyViews(null, tagged, null, t)).toEqual([]);
  });

  it("says what the preview holds in each view", () => {
    expect(heldBy("document", "result", reportPdf(), "docx", true)).toBe("reading");
    expect(heldBy("document", null, reportPdf(), "xlsx", true)).toBe("tables");
    expect(heldBy("document", null, reportPdf(), "xlsx", false)).toBe("reading");
    expect(heldBy("document", null, notesDocx(), "xlsx", true)).toBe("reading");
    expect(heldBy("document", "structure", reportPdf(), "docx", true)).toBeNull();
    expect(heldBy("paper", "onePage", scan, "pdf", true)).toBe("paper");
    expect(heldBy("preview", "streams", tagged, "wav", true)).toBe("list");
    expect(heldBy("preview", "tags", tagged, "wav", true)).toBeNull();
    expect(heldBy(null, null, tagged, "wav", true)).toBeNull();
  });
});
