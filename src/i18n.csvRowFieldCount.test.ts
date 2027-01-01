import { describe, expect, it } from "vitest";
import { errorBody, makeTranslator, type Lang } from "./i18n";
import { CHECKS, CODES, TRANSLATED } from "./testing/locales";

const SHORT_FIX = "add the missing values to line 3, or delete the line if it is a note such as a footer";
const LONG_FIX = "remove the extra values from line 3, or put double quotes around a value that holds the separator";

function engine(expected: number, found: number): string {
  const noun = found === 1 ? "field" : "fields";
  const fix = found > expected ? LONG_FIX : SHORT_FIX;
  return `line 3 has ${found} ${noun} where ${expected} expected; every row must have as many fields as the first row, so ${fix}`;
}

function body(lang: Lang, expected: number, found: number): string {
  const detail = engine(expected, found);
  return errorBody(makeTranslator(lang), {
    kind: "read-failed",
    message: "ENGINE",
    fields: {
      path: "f.csv",
      detail,
      detailTag: "csv-row-field-count",
      line: "3",
      expected: String(expected),
      found: String(found),
    },
  });
}

const ROWS: [string, number, number][] = [
  ["one-field row", 2, 1],
  ["short row", 3, 2],
  ["long row", 2, 3],
];

describe("ragged-row refusal", () => {
  for (const [name, expected, found] of ROWS) {
    it(`renders the engine sentence through the English template for a ${name}`, () => {
      const t = makeTranslator("en");
      expect(body("en", expected, found)).toBe(t("errorBodyReadFailed", { path: "f.csv", detail: engine(expected, found) }));
    });

    for (const lang of TRANSLATED) {
      it(`localizes a ${name} in ${lang}`, () => {
        const shown = body(lang, expected, found);
        expect(shown).not.toBe("ENGINE");
        expect(shown).not.toContain("every row must have");
        expect(shown).not.toMatch(/\{\w+\}|\||\b(zero|one|two|few|many|other) /);
      });
    }
  }

  for (const lang of CODES) {
    const { oneField, twoFields, shortFix, longFix } = CHECKS[lang].raggedRow;
    it(`picks the noun form, and the long-row fix only above the expected count, in ${lang}`, () => {
      expect(body(lang, 2, 1)).toContain(oneField);
      expect(body(lang, 3, 2)).toContain(twoFields);
      expect(body(lang, 3, 2)).toContain(shortFix);
      expect(body(lang, 3, 2)).not.toContain(longFix);
      expect(body(lang, 2, 2)).toContain(shortFix);
      expect(body(lang, 2, 3)).toContain(longFix);
      expect(body(lang, 2, 3)).not.toContain(shortFix);
    });
  }
});
