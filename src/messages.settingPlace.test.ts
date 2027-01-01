import { describe, expect, it } from "vitest";
import { outcomeChanges } from "./beforeConvert";
import { LANGS, MESSAGES, errorBody, makeTranslator } from "./i18n";
import type { AppError, NoteDetail } from "./ipc.generated";
import { dataMessages, failureMessage } from "./messages";
import { ok } from "./testing/folderPlan";
import { inspection } from "./testing/inspection";

const refused = (detailTag: string, over: Record<string, string> = {}): AppError => ({
  kind: "invalid-data",
  message: "ENGINE",
  fields: { path: "/d/a.csv", expected: "UTF-8 text", expectedTag: "name", detail: "x", detailTag, byte: "0xE9", line: "2", ...over },
});
const REFUSED: [string, AppError][] = [
  ["another code page", refused("not-utf8-delimited")],
  ["another script", refused("not-utf8-delimited", { legacy: "non-latin" })],
  ["double-byte text", refused("not-utf8-delimited", { legacy: "double-byte" })],
  ["the wrong encoding", refused("invalid-encoded-text", { encoding: "GBK", offset: "7" })],
];
const read = inspection({
  suggestedDelimiter: ";",
  textReading: { delimiter: ";", delimiterSource: "detected", encoding: "Windows-1252", encodingSource: "detected" },
});

const PLAN_SETTINGS = ["planSettingsTitle", "planSettingsTitleFiles"] as const;
const note = (kind: NoteDetail["kind"], key: string | null): NoteDetail => ({ kind, key, columns: [], count: null });

describe.each(LANGS)("the place of a text setting in $label", ({ code }) => {
  const t = makeTranslator(code);

  it.each(REFUSED)("is Inspect for one open file and the settings of the run for a folder or a selection: %s", (_, error) => {
    expect(errorBody(t, error)).toContain(MESSAGES[code].inspect);
    expect(failureMessage(error, t).body).toContain(MESSAGES[code].inspect);
    for (const place of PLAN_SETTINGS) {
      expect(failureMessage(error, t, place).body).toContain(MESSAGES[code][place]);
      expect(failureMessage(error, t, place).body).not.toContain(MESSAGES[code].inspect);
    }
  });

  it("is named the same way by the notices", () => {
    const single = dataMessages(read, t, () => {});
    expect(single.map(({ id }) => id)).toEqual(["encoding", "separator"]);
    expect(single[0].body).toContain(MESSAGES[code].inspect);
    expect(single[1]).toMatchObject({ body: undefined, action: { label: t("noticeSeparatorAction", { name: t("separatorCommas") }) } });
    const converted = { ...ok("a.csv"), noteDetails: [note("detectedEncoding", "Windows-1252"), note("suggestedDelimiter", ";")] };
    for (const place of PLAN_SETTINGS) {
      const rows = outcomeChanges(converted, "parquet", t, place);
      expect(rows.map(({ id }) => id)).toEqual(["encoding", "separator"]);
      for (const { body } of rows) expect(body).toContain(MESSAGES[code][place]);
    }
  });

  it("is named the same way when a text may not be a table", () => {
    const [single] = dataMessages(inspection({ looksNonTabular: true }), t, () => {});
    expect(single.body).toContain(MESSAGES[code].inspect);
    const [row] = outcomeChanges({ ...ok("notes.txt"), noteDetails: [note("nonTabular", null)] }, "parquet", t, "planSettingsTitle");
    expect(row.body).toContain(MESSAGES[code].planSettingsTitle);
    expect(row.body).not.toContain(MESSAGES[code].inspect);
  });
});
