import { describe, expect, it } from "vitest";
import { LANGS, makeTranslator } from "./i18n";

const ar = makeTranslator("ar");

describe("calm bar wording", () => {
  it("says where the file is saved with the words the Arabic interface already uses", () => {
    expect(ar("planNextToOriginal")).toBe("بجوار الملف الأصلي");
    expect(ar("planSaved")).toBe("بجوار الملف الأصلي");
    expect(ar("planAriaBare")).toContain("بجوار الملف الأصلي");
    expect(ar("targetChoose", { target: "Parquet" })).toBe(`${ar("convertTo")}: Parquet. اختر الهدف`);
  });

  it("isolates both formats around the Arabic arrow so it points at the target", () => {
    expect(ar("adjustTitle", { from: "CSV", to: "Parquet" })).toBe("إعدادات ⁦CSV⁩ ← ⁦Parquet⁩");
    expect(ar("adjustFixed", { from: "CSV", to: "Parquet" })).toMatch(/⁨CSV⁩.*⁨Parquet⁩/);
  });

  it("names a beta target without brackets in every language", () => {
    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(t("targetChooseBeta", { target: "PNG" }), code).toMatch(/PNG(?:[,،] |[、，])[^()]+(?:\. |。)/);
      expect(t("betaSuffix"), code).toMatch(/^\(.+\)$/);
    }
  });
});
