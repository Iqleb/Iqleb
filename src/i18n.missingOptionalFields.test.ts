import { describe, expect, it } from "vitest";
import { errorBody, makeTranslator, type Lang } from "./i18n";
import { CODES } from "./testing/locales";
const MESSAGE = "ENGINE-ENGLISH";

function body(lang: Lang, fields: Record<string, string>): string {
  return errorBody(makeTranslator(lang), { kind: "invalid-data", message: MESSAGE, fields });
}

const UTF32 = { path: "u.json", expected: "UTF-8 text", expectedTag: "name", detailTag: "not-utf8", encoding: "utf-32le", line: "1", detail: "x" };
const DELIMITED = { path: "u.csv", expected: "UTF-8 text", expectedTag: "name", detailTag: "not-utf8-delimited", line: "3", detail: "x" };
const LATE_KEY = { path: "u.json", expected: "JSON", expectedTag: "name", detailTag: "json-late-key", key: "zip", detail: "x" };

describe("optional detail fields the engine omits", () => {
  for (const lang of CODES) {
    it(`localises a BOM-less UTF-32 file in ${lang}`, () => {
      const shown = body(lang, UTF32);
      expect(shown).not.toBe(MESSAGE);
      expect(shown).not.toContain("{");
    });

    it(`localises not-utf8-delimited without a byte in ${lang}`, () => {
      const shown = body(lang, DELIMITED);
      expect(shown).not.toBe(MESSAGE);
      expect(shown).toContain("3");
    });

    it(`localises json-late-key without a position in ${lang}`, () => {
      const shown = body(lang, LATE_KEY);
      expect(shown).not.toBe(MESSAGE);
      expect(shown).toContain("zip");
    });

    it(`still uses the byte variants when the byte is present in ${lang}`, () => {
      expect(body(lang, { ...UTF32, byte: "0x00" })).toContain("0x00");
      expect(body(lang, { ...DELIMITED, byte: "0xEB" })).toContain("0xEB");
      expect(body(lang, { ...LATE_KEY, atKind: "line", atNumber: "7" })).toContain("7");
    });
  }
});
