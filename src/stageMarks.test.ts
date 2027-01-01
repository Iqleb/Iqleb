import { describe, expect, it } from "vitest";
import type { DesktopInspection } from "./ipc.generated";
import { isTableTarget, stageMarks } from "./stageMarks";
import { inspection } from "./testing/inspection";

const pdf = inspection({
  format: "pdf",
  family: "document",
  pdf: { pages: 3, positionedText: 20, tables: 0, images: 1, imageFallbackPages: 1, textPreview: "", diagnostics: [] },
});
const word = inspection({ format: "docx", family: "document" });
const SCANNED = [{ id: "pdf-scanned" }];
const PLAIN = [{ id: "plain-text" }];

const CASES: [string, DesktopInspection, string, { id: string }[], ReturnType<typeof stageMarks>][] = [
  ["a scanned page going to Word", pdf, "docx", SCANNED, { scanned: "markStaysPicture", picture: null }],
  ["a scanned page going to Word with no notice", pdf, "docx", [], { scanned: null, picture: null }],
  ["a scanned page going to a workbook", pdf, "xlsx", SCANNED, { scanned: "markNoTables", picture: null }],
  ["a scanned page going to CSV", pdf, "csv", SCANNED, { scanned: "markNoTables", picture: null }],
  ["a scanned page going to PowerPoint", pdf, "pptx", SCANNED, { scanned: "markStaysPicture", picture: null }],
  ["a scanned page going to Markdown", pdf, "markdown", SCANNED, { scanned: "markPictureLeftOut", picture: null }],
  ["a scanned page going to HTML", pdf, "html", SCANNED, { scanned: "markPictureLeftOut", picture: null }],
  ["a notice about scans on a file that is not a PDF", word, "docx", SCANNED, { scanned: null, picture: null }],
  ["a picture going to plain text", word, "plain-text", PLAIN, { scanned: null, picture: "markPictureLeftOut" }],
  ["a picture going to plain text with no notice", word, "plain-text", [], { scanned: null, picture: null }],
  ["a picture going to Markdown", word, "markdown", PLAIN, { scanned: null, picture: null }],
];

describe("stage marks", () => {
  it.each(CASES)("decides %s", (_name, info, target, notices, marks) => {
    expect(stageMarks(info, target, notices)).toEqual(marks);
  });

  it("counts only the table formats as table targets", () => {
    expect(["xlsx", "ods", "csv", "tsv", "parquet"].map(isTableTarget)).toEqual([true, true, true, true, true]);
    expect(["docx", "markdown", "plain-text", "pdf", "toString", "nothing"].map(isTableTarget)).toEqual([false, false, false, false, false, false]);
  });
});
