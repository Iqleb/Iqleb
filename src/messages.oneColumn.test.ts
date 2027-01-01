import { describe, expect, it } from "vitest";
import { makeTranslator } from "./i18n";
import type { DesktopInspection, TextReading } from "./ipc.generated";
import { dataMessages } from "./messages";
import { inspection } from "./testing/inspection";

const t = makeTranslator("en");
const STATS = { nullCount: 0, min: null, max: null, distinct: 2, distinctExact: true };
const SEMICOLON: TextReading = { delimiter: ";", delimiterSource: "chosen", encoding: "UTF-8", encodingSource: "default" };

function info(over: Partial<DesktopInspection> = {}): DesktopInspection {
  return inspection({
    columns: [{ name: "a;b", type: "string", arrowType: "Utf8", stats: STATS }],
    rowCount: 2,
    statsScope: { source: "scan", rows: 2, complete: true },
    textReading: { ...SEMICOLON, delimiter: ",", delimiterSource: "default" },
    ...over,
  });
}

const ids = (file: DesktopInspection) => dataMessages(file, t, () => {}).map((message) => message.id);

describe("one-column hint", () => {
  it("points a one-column delimited file at the Separator field and names the separator in use", () => {
    const [hint] = dataMessages(info(), t, () => {});

    expect(hint.id).toBe("one-column");
    expect(hint.title).toBe("Only one column was found");
    expect(hint.body).toBe("If it uses a separator other than commas, set Separator in Inspect.");
  });

  it("names a chosen separator the same way", () => {
    expect(dataMessages(info({ textReading: SEMICOLON }), t, () => {})[0].body).toContain("semicolons");
  });

  it("stays quiet for two columns", () => {
    const two = info({ columns: [...info().columns, { name: "c", type: "string", arrowType: "Utf8", stats: STATS }] });
    expect(ids(two)).not.toContain("one-column");
  });

  it("leaves a detected separator to the separator notice", () => {
    expect(ids(info({ suggestedDelimiter: ";" }))).toEqual(["separator"]);
  });

  it("leaves a text that is not a table to the not-a-table notice", () => {
    expect(ids(info({ looksNonTabular: true }))).toEqual(["not-a-table"]);
  });

  it("stays quiet without a delimiter in use", () => {
    expect(ids(info({ textReading: { ...SEMICOLON, delimiter: null } }))).toEqual([]);
    expect(ids(info({ textReading: undefined }))).toEqual([]);
  });

  it("points the not-a-table notice at the Separator field too", () => {
    const [message] = dataMessages(info({ looksNonTabular: true }), t, () => {});
    expect(message.body).toContain("Set Separator in Inspect");
  });
});
