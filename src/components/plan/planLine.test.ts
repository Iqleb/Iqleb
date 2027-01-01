import { describe, expect, it } from "vitest";
import { makeTranslator } from "../../i18n";
import { DEFAULT_SAVING } from "../../saving";
import { PLAN, ready, running } from "../../testing/folderPlan";
import { defaults } from "../../testing/inspection";
import { backToChoose, openPlan } from "./model";
import { planLineSentence } from "./planLine";

const t = makeTranslator("en");
const tables = { ...PLAN, files: PLAN.files.filter((file) => file.format === "csv") };
const start = openPlan("/d/shoot", tables, { csv: { to: "parquet", updatedAt: 1 } });
const run = { ...running(start, [], true), values: defaults({ codec: "zstd" }) };
const now = defaults({ codec: "none" });

describe("the sentence of a folder plan", () => {
  it("names the settings of its run, whatever they are now, then the place, then the formats", () => {
    expect(planLineSentence(run, DEFAULT_SAVING, now, t)).toBe("zstd compression · Next to the original · Parquet");
  });

  it.each([
    ["before the first run", start],
    ["once the choices of a finished run are open again", backToChoose(run)],
  ])("names the settings of now %s", (_, phase) => {
    expect(planLineSentence(phase, DEFAULT_SAVING, now, t)).toBe("No compression · Next to the original · Parquet");
  });

  it("names the folder of its run, whatever is chosen now", () => {
    const saved = { ...run, saving: { folder: "/out/first" } };
    expect(planLineSentence(saved, { ...DEFAULT_SAVING, saveTo: "/out/second" }, now, t)).toMatch(/ · In \u2068?first\u2069? · Parquet$/);
  });

  it("names the choice that replaces older files, for a run the one it had", () => {
    const replace = { ...DEFAULT_SAVING, ifExists: "replace" as const };
    expect(planLineSentence(start, replace, now, t)).toBe("No compression · If it exists: Replace · Next to the original · Parquet");
    expect(planLineSentence({ ...run, saving: { onExisting: "replace" } }, DEFAULT_SAVING, now, t)).toContain(" · If it exists: Replace · ");
    expect(planLineSentence({ ...run, saving: { onExisting: "number" } }, replace, now, t)).not.toContain("If it exists");
  });

  it("names that choice before the folder, whose name can push it off a line that is cut from its end, in each language", () => {
    const replace = { ...DEFAULT_SAVING, ifExists: "replace" as const };
    expect((["en", "ar", "es", "fr"] as const).map((lang) => planLineSentence(start, replace, now, makeTranslator(lang)).split(" · ")[1])).toEqual([
      "If it exists: Replace",
      "إذا كان موجودًا: \u2066استبدله\u2069",
      "Si ya existe: Reemplazar",
      "S’il existe déjà\u202f: Remplacer",
    ]);
  });

  it("adds no words for settings at their defaults", () => {
    expect(planLineSentence(ready(), DEFAULT_SAVING, defaults(), t)).not.toMatch(/compression|Quality|Detected/);
  });
});
