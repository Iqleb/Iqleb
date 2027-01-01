import { describe, expect, it } from "vitest";
import { MESSAGES, makeTranslator, type TKey } from "./i18n";
import { CHECKS, CODES, namesSide, TRANSLATED } from "./testing/locales";
const KEYS = [
  "viewLabel", "viewStored", "viewWritten", "viewDifferences", "viewWrittenReading", "viewWrittenFailed", "viewDiffer", "viewSame",
  "viewAllText", "rowsAsWritten", "rowsAsStored", "diffStruck", "diffCell", "outlineColumns", "outlinePicture", "outlineDiffer",
  "outlineAllText", "outlineDetected", "outlineSetByFile", "outlinePixels", "outlineOnDisk", "outlineColour", "outlineFrames",
  "captionFileAsIs", "widthOutline",
] as const satisfies readonly TKey[];
const COUNTS = [0, 1, 2, 3, 11, 100];

describe("the wording of the table views and the outlines", () => {
  it("is translated, not copied from English", () => {
    for (const key of KEYS) {
      for (const lang of TRANSLATED) {
        if (CHECKS[lang].sameAsEnglish.includes(key)) continue;
        expect(MESSAGES[lang][key], `${lang} ${key}`).not.toBe(MESSAGES.en[key]);
      }
    }
  });

  it.each(CODES)("%s words the count of the view bar as of the values shown, for every count", (lang) => {
    const t = makeTranslator(lang);
    for (const count of COUNTS) {
      const text = t("viewDiffer", { count });
      expect(text, `${lang} ${count}`).toMatch(new RegExp(CHECKS[lang].shownValues));
      expect(text, `${lang} ${count}`).not.toMatch(/[{}|]/);
    }
    expect(MESSAGES[lang].viewSame).toMatch(new RegExp(CHECKS[lang].shownValues));
  });

  it.each(CODES)("%s claims no count for the whole file in any sentence of the views", (lang) => {
    for (const key of KEYS) expect(MESSAGES[lang][key], `${lang} ${key}`).not.toMatch(new RegExp(CHECKS[lang].wholeFile, "i"));
  });

  it.each(CODES)("%s renders the counted sentences without leftovers", (lang) => {
    const t = makeTranslator(lang);
    for (const count of COUNTS) {
      for (const text of [
        t("outlineDiffer", { count }),
        t("rowsAsWritten", { count, rows: "R" }),
        t("rowsAsStored", { count, rows: "R", format: "F" }),
      ]) {
        expect(text, `${lang} ${count}`).not.toMatch(/[{}|]|\b(zero|one|two|few|many|other) /);
      }
    }
  });

  it("says what the issue asks for in English", () => {
    const t = makeTranslator("en");
    expect(t("viewDiffer", { count: 3 })).toBe("3 of the values shown differ");
    expect(t("viewSame")).toBe("The rows shown are stored exactly as written");
    expect(t("rowsAsWritten", { count: 10, rows: "First 10 rows" })).toBe("First 10 rows, as the file has them");
    expect(t("rowsAsStored", { count: 10, rows: "First 10 rows", format: "Parquet" })).toBe("First 10 rows, as Parquet will hold them");
    expect(t("diffCell", { written: "129.00", stored: "129" })).toBe("Written 129.00, stored 129");
    expect(t("outlineDiffer", { count: 2 })).toBe("2 differ");
    expect(t("viewWrittenReading")).toBe("Reading the file as written");
    expect(t("outlinePixels", { width: 800, height: 600 })).toBe("800 × 600 px");
    expect(t("captionFileAsIs")).toBe("The file as it is");
  });

  it("isolates the format and the two values in the Arabic sentences", () => {
    expect(MESSAGES.ar.rowsAsStored).toContain("\u2068{format}\u2069");
    expect(MESSAGES.ar.diffCell).toContain("\u2068{written}\u2069");
    expect(MESSAGES.ar.diffCell).toContain("\u2068{stored}\u2069");
  });

  it("names no side of the screen in the outline's width handle", () => {
    for (const lang of CODES) expect(MESSAGES[lang].widthOutline).not.toMatch(namesSide(lang));
  });
});
