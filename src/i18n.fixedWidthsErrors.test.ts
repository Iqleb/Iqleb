import { describe, expect, it } from "vitest";
import { errorBody, errorTitle, makeTranslator } from "./i18n";
import type { AppError } from "./ipc.generated";
import { CODES } from "./testing/locales";

const refusal = (reason: string, item = "", limit = "0"): AppError => ({
  kind: "invalid-fixed-widths",
  message: "English fallback",
  fields: { given: "10,x", reason, item, limit },
});

const REASONS = [
  "empty-entry",
  "too-many-columns",
  "mixed",
  "malformed-pair",
  "zero",
  "too-large",
  "not-a-number",
  "ends-before-start",
  "overlaps",
] as const;

describe("invalid-fixed-widths error", () => {
  it.each(CODES)("is localised in %s for every reason", (lang) => {
    const t = makeTranslator(lang);
    expect(errorTitle(t, "invalid-fixed-widths")).toBe(t("errorInvalidFixedWidths"));
    for (const reason of REASONS) {
      const body = errorBody(t, refusal(reason, "x-3", "4096"));
      expect(body).not.toBe("English fallback");
      expect(body).toContain("10,x");
      expect(body).not.toMatch(/\{\w+\}/);
    }
    expect(errorBody(t, refusal("with-markers"))).not.toBe("English fallback");
  });

  it("names the offending item and limit in English", () => {
    const t = makeTranslator("en");
    expect(errorBody(t, refusal("not-a-number", "x"))).toBe(
      "'10,x' isn’t a column layout: 'x' is not a whole number. Give widths such as 10,5,8, or 1-based inclusive start-end pairs such as 1-10,11-15,16-23.",
    );
    expect(errorBody(t, refusal("too-many-columns", "", "4096"))).toContain("more than 4,096 columns");
  });

  it("keeps the engine message for a reason it does not know", () => {
    expect(errorBody(makeTranslator("en"), refusal("future-reason"))).toBe("English fallback");
  });
});
