import { describe, expect, it } from "vitest";
import { errorBody, makeTranslator, type Lang } from "./i18n";
import table from "./i18n.oursParams.json";
import { CODES } from "./testing/locales";
const MESSAGE = "ENGINE-ENGLISH";
type Entry = { required: string[]; optional: string[]; shapes: Record<string, string>[] };
const SHAPES = table as unknown as Record<string, Entry>;

function body(lang: Lang, detailTag: string, shape: Record<string, string>): string {
  return errorBody(makeTranslator(lang), {
    kind: "invalid-data",
    message: MESSAGE,
    fields: { path: "f.bin", expected: "JSON", expectedTag: "name", detailTag, detail: "x", ...shape },
  });
}

describe("every engine detail shape", () => {
  for (const [tag, entry] of Object.entries(SHAPES)) {
    it(`${tag} shows each optional field both absent and present`, () => {
      for (const name of entry.optional) {
        expect(entry.shapes.some((shape) => name in shape), name).toBe(true);
        expect(entry.shapes.some((shape) => !(name in shape)), name).toBe(true);
      }
    });

    for (const lang of CODES) {
      it(`${tag} renders every shape in ${lang}`, () => {
        for (const shape of entry.shapes) {
          const shown = body(lang, tag, shape);
          const label = `${lang} ${JSON.stringify(shape)}`;
          expect(shown, label).not.toBe(MESSAGE);
          expect(shown, label).not.toContain(MESSAGE);
          expect(shown, label).not.toMatch(/\{\w+\}/);
        }
      });
    }
  }
});
