import { describe, expect, it } from "vitest";
import { LANGS, makeTranslator } from "./i18n";
import type { ConvertOutcome, NoteDetail } from "./ipc.generated";
import { columnFlags, doneMessages, foundMessages } from "./messages";
import { inspection } from "./testing/inspection";

const en = makeTranslator("en");
const fell = (over: Partial<NoteDetail> = {}) =>
  ({ kind: "declaredTypeFallback", key: "Int64", columns: ["qty"], count: 4, ...over }) as NoteDetail;
const BODY = "Set to Whole number by you. A value at line 4 doesn’t fit, so every value of this column is kept as written.";

describe("a declared type the engine could not keep", () => {
  it("is a notice naming the column, the requested type and the first line that does not fit", () => {
    expect(foundMessages([fell()], en)).toEqual([{ id: "kept-as-text:qty", title: "qty is kept as text", body: BODY }]);
  });

  it("is one notice per column", () => {
    const messages = foundMessages([fell(), fell({ key: "Date32", columns: ["when"], count: 9 })], en);
    expect(messages.map((message) => message.title)).toEqual(["qty is kept as text", "when is kept as text"]);
    expect(messages[1].body).toContain("Set to Date by you. A value at line 9");
  });

  it("names no line when the engine reports none", () => {
    expect(foundMessages([fell({ count: null })], en)[0].body).toBe(
      "Set to Whole number by you. A value doesn’t fit, so every value of this column is kept as written.",
    );
  });

  it("comes from the outcome after converting", () => {
    const outcome = { rows: 3, inputBytes: 1, outputBytes: 1, outputPath: "/d/o.parquet", durationMs: 1, noteDetails: [fell()] } as ConvertOutcome;
    const messages = doneMessages(inspection(), outcome, "parquet", en);
    expect(messages.filter((message) => message.id === "kept-as-text:qty")).toEqual([{ id: "kept-as-text:qty", title: "qty is kept as text", body: BODY }]);
  });

  it("is said again after converting when the reading before the conversion already said it", () => {
    const outcome = { rows: 3, inputBytes: 1, outputBytes: 1, outputPath: "/d/o.parquet", durationMs: 1, noteDetails: [fell()] } as ConvertOutcome;
    const messages = doneMessages(inspection({ noteDetails: [fell()] }), outcome, "parquet", en);
    expect(messages.filter((message) => message.id === "kept-as-text:qty")).toEqual([{ id: "kept-as-text:qty", title: "qty is kept as text", body: BODY }]);
  });

  it("does not also flag the column as changed by the target", () => {
    expect(columnFlags([fell()], en).has("qty")).toBe(false);
  });

  it.each(LANGS.map((lang) => lang.code))("fills every placeholder in %s", (lang) => {
    const [message] = foundMessages([fell()], makeTranslator(lang));
    expect(`${message.title}${message.body}`).toMatch(/^[^{}]+$/);
    expect(message.title).toContain("qty");
    expect(message.body).toContain("4");
  });
});
