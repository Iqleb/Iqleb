import { describe, expect, it } from "vitest";
import { makeTranslator } from "./i18n";
import type { ConvertOutcome, NoteDetail } from "./ipc.generated";
import { doneMessages } from "./messages";
import { inspection } from "./testing/inspection";

const t = makeTranslator("en");
const leftOut: NoteDetail = { kind: "contentLeftOut", key: "alarm", columns: [], count: 3 };
const written: ConvertOutcome = { rows: 4, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "/d/a.csv", noteDetails: [leftOut] };

describe("content left out by a reader", () => {
  it("names the construct and counts it as a loss", () => {
    expect(doneMessages(inspection({}), written, "csv", t)).toEqual([
      { id: "content-left-out-alarm", title: "3 items of alarm were left out", body: "Iqleb does not read this kind of content, so the output does not have it.", tone: "loss" },
    ]);
  });
});
