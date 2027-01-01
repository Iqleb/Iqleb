import { describe, expect, it } from "vitest";
import { errorBody, makeTranslator, type Lang } from "./i18n";
import { CHECKS, CODES } from "./testing/locales";
const MESSAGE = "ENGINE-ENGLISH";

function body(lang: Lang, fields: Record<string, string>): string {
  return errorBody(makeTranslator(lang), { kind: "invalid-data", message: MESSAGE, fields });
}

const DELIMITED = { path: "a.srt", expected: "UTF-8 text", expectedTag: "name", detailTag: "not-utf8-delimited", line: "3", byte: "0xE3", detail: "x" };

describe("the non-UTF-8 refusal for Arabic, Hebrew, Cyrillic, Greek and Chinese bytes", () => {
  for (const lang of CODES) {
    it(`lists every page for non-Latin bytes in ${lang}`, () => {
      const shown = body(lang, { ...DELIMITED, legacy: "non-latin" });
      for (const page of ["Windows-1256", "Windows-1255", "ISO-8859-6", "Windows-1251", "Windows-1253"]) {
        expect(shown, page).toContain(page);
      }
      expect(shown).toContain("0xE3");
      expect(shown).not.toContain("{");
    });

    it(`advises re-saving for double-byte bytes in ${lang}`, () => {
      const shown = body(lang, { ...DELIMITED, legacy: "double-byte" });
      expect(shown).toContain("UTF-8");
      expect(shown).not.toContain("Windows-1256");
      expect(shown).not.toContain("{");
    });

    it(`names the Central European and Turkish pages beside Windows-1252 in ${lang}`, () => {
      const withoutByte = Object.fromEntries(Object.entries(DELIMITED).filter(([name]) => name !== "byte"));
      for (const shown of [body(lang, DELIMITED), body(lang, withoutByte)]) {
        for (const page of ["Windows-1252", "Windows-1250", "Windows-1254"]) expect(shown).toContain(page);
        expect(shown).not.toContain("{");
      }
    });

    it(`ends the advice with one full stop in ${lang}`, () => {
      expect(body(lang, DELIMITED).match(/[.。]*$/)?.[0]).toBe(CHECKS[lang].says.saveAsUtf8.slice(-1));
    });

    it(`keeps the Windows-1252 advice without a legacy field in ${lang}`, () => {
      expect(body(lang, DELIMITED)).toContain("Windows-1252");
      expect(body(lang, DELIMITED)).not.toContain("Windows-1256");
    });
  }
});
