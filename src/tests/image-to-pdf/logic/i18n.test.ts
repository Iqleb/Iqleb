import { describe, expect, it } from "vitest";
import { errorBody, LANGS, makeTranslator } from "../../../i18n";

describe("image to PDF error details", () => {
  it.each([
    { tag: "pdf-too-many-pages", fields: { pageLimit: "10,000" } },
    { tag: "pdf-output-too-large", fields: {} as Record<string, string> },
  ])("localizes $tag in every language", ({ tag, fields }) => {
    const detail = `engine English for ${tag}`;
    const error = {
      kind: "invalid-data",
      message: `'in.png' isn't valid: ${detail}`,
      fields: { path: "in.png", expected: "PNG", expectedTag: "name", detail, detailTag: tag, ...fields },
    };
    for (const { code } of LANGS) {
      const body = errorBody(makeTranslator(code), error);
      expect(body, code).toContain("in.png");
      for (const value of Object.values(fields)) expect(body, `${code}: ${value}`).toContain(value);
      expect(body, code).not.toContain("{");
      expect(body, code).not.toContain(detail);
    }
  });
});
