import { expect, it } from "vitest";
import { MESSAGES, makeTranslator, type TKey } from "./i18n";
import { CODES } from "./testing/locales";

const KEYS = [
  "scannedPageCount",
  "markStaysPicture",
  "markNoTables",
  "markPictureLeftOut",
  "pictureRow",
  "captionWholeFile",
  "captionFirstPart",
  "captionFirstPages",
  "pdfTablesOf",
  "pdfTableLowConfidence",
  "captionPdfTables",
  "pdfTablesFirst",
  "pdfTableRowsFirst",
  "pdfTablesNone",
  "colourGreyscale",
  "colourTransparency",
  "pictureOriginal",
  "pictureResult",
  "captionPictureHolds",
  "pictureViewResult",
  "pictureViewOriginal",
  "pictureViewBoth",
  "pagesOnPaperOf",
  "pageOfName",
  "pageScaled",
  "pageOwnSize",
  "pageFills",
  "captionPagesOnPaper",
  "captionPagesMargin",
  "pagesFirst",
  "pagesPlanning",
] as const satisfies readonly TKey[];

it("words the document, PDF and picture stage differently in each language", () => {
  for (const key of KEYS) {
    if (key === "pictureViewOriginal") continue;
    for (const lang of CODES.slice(1)) expect(MESSAGES[lang][key], `${lang} ${key}`).not.toBe(MESSAGES.en[key]);
  }
});

it("isolates the file name in the Arabic templates", () => {
  for (const key of ["pdfTablesOf", "pagesOnPaperOf", "pageOfName"] as const) expect(MESSAGES.ar[key]).toContain("\u2068{name}\u2069");
});

it("counts scanned pages and first rows in every plural form each language needs", () => {
  for (const lang of CODES) {
    const t = makeTranslator(lang);
    for (const count of [0, 1, 2, 3, 11, 100, 1_000_000]) {
      expect(t("scannedPageCount", { count }), `${lang} ${count}`).not.toMatch(/[{|}]/);
      expect(t("pdfTableRowsFirst", { count }), `${lang} ${count}`).not.toMatch(/[{|}]/);
    }
  }
});
