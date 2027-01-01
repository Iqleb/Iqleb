import { expect, it } from "vitest";
import { LANGS, MESSAGES, type TKey } from "./i18n";
import { CHECKS } from "./testing/locales";

const COMPARISONS: TKey[] = ["checkValuesDetail", "errorBodyVerifyReadFailed", "errorBodyVerifyImageMismatch"];

it("a check is described as a comparison with what Iqleb read", () => {
  for (const { code } of LANGS) {
    for (const key of COMPARISONS) {
      expect(MESSAGES[code][key], `${code} ${key}`).toMatch(new RegExp(CHECKS[code].readFromOriginal));
    }
  }
});
