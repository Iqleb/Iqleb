import { describe, expect, it } from "vitest";
import { printsTable } from "../../../formats";
import { isPdfOrientation, isPdfSheetMode, pdfArgs } from "../../../state";
import { PDF_DEFAULTS } from "../fixtures";

describe("table PDF options in the IPC arguments", () => {
  it("sends orientation and header repetition with the page options", () => {
    expect(pdfArgs({ ...PDF_DEFAULTS, orientation: "landscape", repeatHeader: false })).toEqual({
      pageSize: "original",
      marginMm: 0,
      orientation: "landscape",
      repeatHeader: false,
      allFrames: false,
      allSheets: false,
    });
  });

  it("marks every sheet in one PDF only when asked", () => {
    expect(pdfArgs(PDF_DEFAULTS, false, true).allSheets).toBe(true);
    expect(pdfArgs(PDF_DEFAULTS).allSheets).toBe(false);
  });

  it("recognises only the documented orientations and sheet modes", () => {
    expect(["auto", "portrait", "landscape"].every(isPdfOrientation)).toBe(true);
    expect(isPdfOrientation("sideways")).toBe(false);
    expect(["combined", "separate"].every(isPdfSheetMode)).toBe(true);
    expect(isPdfSheetMode("merged")).toBe(false);
  });
});

describe("which inputs print a table", () => {
  it("names the spreadsheet and delimited formats, never images or PDFs", () => {
    for (const format of ["csv", "tsv", "xlsx", "xls", "xlsb", "ods"]) expect(printsTable(format)).toBe(true);
    for (const format of ["png", "gif", "pdf", "parquet"]) expect(printsTable(format)).toBe(false);
  });
});
