import { describe, expect, it } from "vitest";
import { makeTranslator } from "./i18n";
import { CHECKS, CODES } from "./testing/locales";

describe.each(CODES)("what Help says about a conversion, in %s", (lang) => {
  const t = makeTranslator(lang);

  it("calls the place next to the original the default, as Save to can change it", () => {
    expect(t("helpConvertBody")).toContain(CHECKS[lang].says.byDefault);
  });

  it("gives several files a target for each kind, not one for all", () => {
    expect(t("helpCheckBody")).toContain(CHECKS[lang].says.eachKind);
  });
});
