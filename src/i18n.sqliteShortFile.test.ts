import { describe, expect, it } from "vitest";
import { errorBody, makeTranslator } from "./i18n";
import { TRANSLATED } from "./testing/locales";

const detail = "the file is shorter than its header says";
const error = {
  kind: "invalid-data",
  message: `'cut.sqlite' isn't valid — expected a SQLite database: ${detail}`,
  fields: {
    path: "cut.sqlite",
    expected: "a SQLite database",
    expectedTag: "sqlite-database",
    detail,
    detailTag: "sqlite-file-ends-before-header-size",
  },
};

describe("a SQLite file shorter than its header says", () => {
  it("keeps the English wording", () => {
    expect(errorBody(makeTranslator("en"), error)).toContain(detail);
  });

  it("is localized in every other language", () => {
    for (const locale of TRANSLATED) {
      const body = errorBody(makeTranslator(locale), error);
      expect(body, locale).toContain("cut.sqlite");
      expect(body, locale).not.toContain(detail);
      expect(body, locale).not.toContain("sqlite-file-ends-before-header-size");
    }
  });
});
