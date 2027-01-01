import { describe, expect, it } from "vitest";
import { errorBody, LANGS, interpolate, makeTranslator } from "./i18n";
import { CHECKS } from "./testing/locales";

const SCHEMA_FORMATS = ["Parquet", "Arrow IPC (Feather)", "ORC"];

const duplicateIn = (code: string, format: string) => interpolate(CHECKS[code].duplicateColumn, { name: "a", format });

function duplicate(fields: Record<string, string>) {
  return { kind: "duplicate-column", message: "engine text", fields };
}

describe("binary limits in desktop error texts", () => {
  for (const { code } of LANGS) {
    it(`names the JSON record limit in MiB in ${code}`, () => {
      const t = makeTranslator(code);
      const body = errorBody(t, {
        kind: "json-record-limit",
        message: "engine text",
        fields: { row: "3", size: "16777217", limit: "16777216" },
      });
      expect(body).toContain(CHECKS[code].recordLimit);
      expect(body).not.toMatch(/\d\s(MB|Mo)\b/);
    });
  }
});

describe("duplicate column wording by input format", () => {
  for (const { code } of LANGS) {
    for (const format of SCHEMA_FORMATS) {
      it(`uses the schema wording for ${format} in ${code}`, () => {
        const t = makeTranslator(code);
        const body = errorBody(t, duplicate({ name: "a", format }));
        expect(body).toBe(duplicateIn(code, format));
        expect(body).not.toBe(errorBody(t, duplicate({ name: "a" })));
      });
    }

    it(`keeps the header-row wording without a format in ${code}`, () => {
      const t = makeTranslator(code);
      const body = errorBody(t, duplicate({ name: "a" }));
      expect(body).toContain("a");
      expect(body).not.toBe(duplicateIn(code, "Parquet"));
      expect(body).toBe(t("errorBodyDuplicateColumn").replace("{name}", "a"));
    });
  }
});
