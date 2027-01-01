import { describe, expect, it } from "vitest";
import { copySummary, type Summary } from "./copySummary";
import { makeTranslator } from "./i18n";
import { CODES } from "./testing/locales";

const summary: Summary = {
  output: "C:\\data\\orders.parquet",
  source: "C:\\data\\orders.csv",
  to: "parquet",
  written: "All 1,200 rows written",
  inputBytes: 2048,
  outputBytes: 1024,
  durationMs: 5000,
  verification: "counts",
  options: { codec: "zstd" },
  version: "0.6.2",
};

describe("copy summary", () => {
  it("lists the file, the rows, the size, the time, the check, the options and the version", () => {
    expect(copySummary(summary, makeTranslator("en")).split("\n")).toEqual([
      "orders.parquet, from orders.csv",
      "All 1,200 rows written · 2.0 KB → 1.0 KB · 5 seconds",
      "Check: rows and columns checked by reading the file back",
      "Options: codec: zstd",
      "Iqleb 0.6.2",
    ]);
  });

  it("says so when the route is not checked and leaves out what it does not know", () => {
    const t = makeTranslator("en");
    const lines = copySummary({ output: "/d/a.pdf", source: "/d/a.png", to: "pdf", written: null }, t).split("\n");
    expect(lines).toEqual(["a.pdf, from a.png", "Check: not checked by reading the file back"]);
  });

  it("counts the files of a run that wrote several into one, and leaves out how the run was asked for", () => {
    const run = { ...summary, output: "/d/photos.pdf", to: "pdf", sources: 2, options: { mode: "combined" } };
    expect(["en", "ar", "es", "fr"].map((lang) => copySummary(run, makeTranslator(lang as "en")).split("\n")[0])).toEqual([
      "photos.pdf, from 2 files",
      "\u2068photos.pdf\u2069، من ملفين",
      "photos.pdf, de 2 archivos",
      "photos.pdf, depuis 2 fichiers",
    ]);
    expect(copySummary(run, makeTranslator("en"))).not.toMatch(/Options|mode/);
  });

  it("says that the older file was replaced, without its folder", () => {
    const lines = copySummary({ ...summary, replaced: true }, makeTranslator("en")).split("\n");
    expect(lines[1]).toBe("All 1,200 rows written · 2.0 KB → 1.0 KB · 5 seconds · the older file was replaced");
  });

  it("is written in the app language", () => {
    const lines = copySummary(summary, makeTranslator("ar")).split("\n");
    expect(lines).toHaveLength(5);
    expect(lines[0]).toBe("\u2068orders.parquet\u2069، من \u2068orders.csv\u2069");
    expect(lines[1]).toContain("\u2066\u20662.0 KB\u2069\u2069 ← \u2066\u20661.0 KB\u2069\u2069");
    expect(lines[2]).toBe("الفحص: \u2068فُحصت الصفوف والأعمدة بقراءة الملف من جديد\u2069");
    expect(lines[3]).toBe("الخيارات: \u2068codec: zstd\u2069");
    expect(lines[4]).toBe("Iqleb 0.6.2");
  });

  it.each([
    ["C:\\Users\\Lina Haddad\\Documents\\orders.parquet", "C:\\Users\\Lina Haddad\\Desktop\\orders.csv"],
    ["/home/lina/Documents/orders.parquet", "/home/lina/Desktop/orders.csv"],
  ])("holds no folder in any language: %s", (output, source) => {
    for (const lang of CODES) {
      const t = makeTranslator(lang);
      const text = copySummary({ ...summary, output, source }, t);
      expect(text.split("\n")).toHaveLength(5);
      expect(text).toContain("orders.parquet");
      expect(text).toContain("orders.csv");
      expect(text).not.toMatch(/lina|Documents|Desktop|[\\/]/i);
      expect(text).not.toContain(t("savedIn"));
    }
  });
});
