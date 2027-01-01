import { describe, expect, it } from "vitest";
import { MESSAGES, makeTranslator, type TKey } from "./i18n";
import { CHECKS, CODES, namesSide, TRANSLATED } from "./testing/locales";
const KEYS = [
  "outlinePages", "outlineDocument", "outlineSlides", "outlineStreams", "outlineCues", "outlineFolders", "outlineFamilies", "outlineFont",
  "outlineModel", "outlineSlide", "outlineList", "outlineItems", "outlineTable", "outlineTableSize", "outlineCode", "outlineLines",
  "outlineCodecLanguage", "outlineOnlyText", "outlineChanges", "viewNothingChanges", "viewStructure", "viewAllPages", "viewOnePage",
  "viewTags", "captionStructure", "captionOnePage", "structureTables", "structurePictures", "structureScanned", "structureHeadings",
  "structureParagraphs", "structureOnPages", "structureCounted",
] as const satisfies readonly TKey[];
const COUNTS = [0, 1, 2, 3, 11, 100];

describe("the wording of the family outlines and views", () => {
  it("is translated, not copied from English", () => {
    for (const key of KEYS) {
      for (const lang of TRANSLATED) {
        if (CHECKS[lang].sameAsEnglish.includes(key) || !/\p{L}/u.test(MESSAGES.en[key].replace(/\{\w+\}/g, ""))) continue;
        expect(MESSAGES[lang][key], `${lang} ${key}`).not.toBe(MESSAGES.en[key]);
      }
    }
  });

  it.each(CODES)("%s renders every sentence without leftovers", (lang) => {
    const t = makeTranslator(lang);
    for (const count of COUNTS) {
      for (const text of [
        t("outlineItems", { count }),
        t("outlineLines", { count }),
        t("structureOnPages", { count, pages: "P" }),
        t("outlineTableSize", { rows: count, columns: 4 }),
        t("outlineSlide", { number: count }),
        t("outlineCodecLanguage", { codec: "aac", language: "eng" }),
        t("structureCounted", { pictures: "4" }),
      ]) {
        expect(text, `${lang} ${count}`).not.toMatch(/[{}|]|\b(zero|one|two|few|many|other) /);
      }
    }
  });

  it("says what the issue asks for in English", () => {
    const t = makeTranslator("en");
    expect(t("viewNothingChanges")).toBe("Nothing here changes the file");
    expect(t("outlineOnlyText")).toBe("Only text and times");
    expect(t("outlineItems", { count: 3 })).toBe("3 items");
    expect(t("outlineTableSize", { rows: 2, columns: 4 })).toBe("2 × 4");
    expect(t("structureOnPages", { count: 2, pages: "1 and 3" })).toBe("on pages 1 and 3");
    expect(t("structureOnPages", { count: 1, pages: "3" })).toBe("on page 3");
    expect([t("viewStructure"), t("viewAllPages"), t("viewOnePage"), t("viewTags")]).toEqual(["Structure", "All pages", "One page", "Tags"]);
  });

  it("names no side of the screen", () => {
    for (const lang of CODES) {
      for (const key of KEYS) expect(MESSAGES[lang][key], `${lang} ${key}`).not.toMatch(namesSide(lang));
    }
  });
});
