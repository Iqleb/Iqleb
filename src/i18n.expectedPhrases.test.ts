import { describe, expect, it } from "vitest";
import { errorBody, makeTranslator, type Lang } from "./i18n";
import { CHECKS, CODES, TRANSLATED } from "./testing/locales";
const PHRASES: [string, string][] = [
  ["UTF-8 text", "utf8"],
  ["UTF-16LE text", "encoded"],
  ["Windows-1252 text", "encoded"],
  ["a .csv text file", "textFile"],
  ["gzip-compressed data", "compressed"],
  ["zstd-compressed data", "compressed"],
  ["bzip2 data", "codecData"],
  ["gzip data", "codecData"],
  ["an Excel (.xlsx) workbook", "excel"],
  ["an Excel (.xlsm) workbook", "excel"],
  ["an Excel (.xlsb) workbook", "excel"],
  ["an OpenDocument (.ods) spreadsheet", "ods"],
  ["an Excel or ODS workbook", "workbook"],
  ["an Avro object container file", "avro"],
  ["ORC file", "orc"],
  ["an Esri Shapefile", "shapefile"],
  ["a dBase table", "dbase"],
  ["a Stata data file", "stata"],
  ["a SAS transport file", "sas"],
  ["a GeoPackage", "geopackage"],
  ["camera RAW", "raw"],
  ["a PNG file", "formatFile"],
  ["features a GeoJSON file can hold", "features"],
  ["an image at most 16,384 px wide and tall to write as WebP", "imageAtMost"],
  ["an image of a size ICO can hold: 1 to 256 px wide and 1 to 256 px tall", "icoSize"],
  ["an image of a size ICNS can hold: 16×16, 32×32 and 1024×1024 px", "icnsSize"],
  ["images of different sizes for one ICO file", "iconSizesDistinct"],
  ["PNG preset ('default', 'fast', or 'best')", "pngPreset"],
];
const ENGLISH_WORDS = ["an", "text", "file", "workbook", "spreadsheet", "compressed", "data", "container", "object", "Excel or ODS"];

function body(lang: Lang, expected: string): string {
  return errorBody(makeTranslator(lang), {
    kind: "invalid-data",
    message: "ENGINE-ENGLISH",
    fields: { path: "f.bin", expected, expectedTag: "name", detailTag: "foreign", detail: "boom" },
  });
}

describe("expected-format phrases", () => {
  it("leaves the English sentence unchanged", () => {
    for (const [phrase] of PHRASES) expect(body("en", phrase)).toContain(phrase);
  });

  for (const lang of TRANSLATED) {
    it(`localises every phrase in ${lang}`, () => {
      const english = ENGLISH_WORDS.filter((word) => !CHECKS[lang].englishWords.includes(word));
      for (const [phrase] of PHRASES) {
        const shown = body(lang, phrase).replace(/\p{Cf}/gu, "");
        expect(shown, phrase).not.toContain(phrase);
        expect(shown.replace(/'f\.bin'/, "").replace(/«boom»/, ""), phrase).not.toMatch(new RegExp(`\\b(${english.join("|")})\\b`));
      }
    });
  }

  it("keeps the codec, encoding and extension parameters", () => {
    for (const lang of CODES) {
      expect(body(lang, "gzip-compressed data")).toContain("gzip");
      expect(body(lang, "Windows-1252 text")).toContain("Windows-1252");
      expect(body(lang, "a .tsv text file")).toContain(".tsv");
      expect(body(lang, "an Excel (.xlsm) workbook")).toContain(".xlsm");
      expect(body(lang, "a PNG file")).toContain("PNG");
      expect(body(lang, "features a KMZ file can hold")).toContain("KMZ");
      expect(body(lang, "an image at most 16,384 px wide and tall to write as WebP")).toContain("16,384");
      expect(body(lang, "an image at most 16,384 px wide and tall to write as WebP")).toContain("WebP");
      expect(body(lang, "an image of a size ICO can hold: 1 to 256 px wide and 1 to 256 px tall")).toContain("256");
      expect(body(lang, "an image of a size ICNS can hold: 16×16, 32×32 and 1024×1024 px")).toContain("16×16, 32×32");
      expect(body(lang, "images of different sizes for one ICO file")).toContain("ICO");
    }
  });

  it("uses the dedicated UTF-8 wording rather than the generic encoding one", () => {
    const t = makeTranslator("ar");
    expect(body("ar", "UTF-8 text")).toContain(t("errorExpectedUtf8Text"));
    expect(body("ar", "UTF-8 text")).not.toContain(t("errorExpectedEncodedText", { encoding: "UTF-8" }));
  });

  it("isolates the Latin parameters of the Arabic phrases", () => {
    expect(body("ar", "a .csv text file")).toContain("\u2066.csv\u2069");
    expect(body("ar", "an Excel (.xlsx) workbook")).toContain("\u2066.xlsx\u2069");
    expect(body("ar", "gzip-compressed data")).toContain("\u2066gzip\u2069");
    expect(body("ar", "UTF-16LE text")).toContain("\u2066UTF-16LE\u2069");
    expect(body("ar", "a PNG file")).toContain("\u2066PNG\u2069");
    expect(body("ar", "features a GPX file can hold")).toContain("\u2066GPX\u2069");
    expect(body("ar", "a dBase table")).toContain("\u2066dBase\u2069");
    expect(body("ar", "an image at most 16,384 px wide and tall to write as WebP")).toContain("\u206616,384\u2069");
    expect(body("ar", "an image of a size ICNS can hold: 16×16, 32×32 and 1024×1024 px")).toContain("\u206616×16, 32×32\u2069");
    expect(body("ar", "images of different sizes for one ICO file")).toContain("\u2066ICO\u2069");
  });

  it("falls back to the engine phrase for an unknown one", () => {
    for (const lang of CODES) expect(body(lang, "a Quux archive")).toContain("a Quux archive");
  });

  it("keeps a bare format name as it is", () => {
    for (const lang of CODES) expect(body(lang, "Parquet")).toContain("Parquet");
  });
});
