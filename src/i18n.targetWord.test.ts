import { describe, expect, it } from "vitest";
import { makeTranslator } from "./i18n";
import { CHECKS, CODES } from "./testing/locales";

describe.each(CODES)("the target of a conversion in Settings, in %s", (lang) => {
  const t = makeTranslator(lang);

  it.each(["settingsRemember", "columnTypesByTarget"] as const)("is called what the app calls it in %s", (key) => {
    expect(t(key)).toMatch(new RegExp(CHECKS[lang].says.target));
  });
});
