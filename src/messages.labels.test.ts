import { describe, expect, it } from "vitest";
import { LANGS, makeTranslator } from "./i18n";
import type { ConvertOutcome, NoteDetail } from "./ipc.generated";
import { backgroundFacts, batchRowMessages, doneMessages } from "./messages";
import { inspection } from "./testing/inspection";

const t = makeTranslator("en");
const report: NoteDetail = { kind: "statisticalFileReport", key: null, columns: ["sex", "grade"], count: 3 };
const leftOut: NoteDetail = { kind: "labelsLeftOut", key: null, columns: ["sex", "grade"], count: 2 };
const survey = inspection({ format: "stata", noteDetails: [report] });
const written = (noteDetails: NoteDetail[]): ConvertOutcome => ({ rows: 4, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "/d/survey.xlsx", noteDetails });

describe("labels left out of a Stata or SAS file", () => {
  it("is one plain message with the number of columns and their names", () => {
    expect(doneMessages(survey, written([report, leftOut]), "xlsx", t)).toEqual([
      {
        id: "labels-left-out",
        title: "2 columns lost their labels",
        body: "Only the stored values were written. Parquet and Arrow files keep the labels.",
        details: ["sex", "grade"],
        detailsAreNames: true,
        tone: "loss",
      },
    ]);
    const one = { ...leftOut, columns: ["sex"], count: 1 };
    expect(doneMessages(survey, written([one]), "xlsx", t)[0]?.title).toBe("1 column lost its labels");
  });

  it("is absent for a file without labels and for an output that keeps them", () => {
    expect(doneMessages(survey, written([report]), "parquet", t)).toEqual([]);
    expect(doneMessages(inspection({ format: "stata" }), written([{ ...report, columns: [], count: 0 }]), "xlsx", t)).toEqual([]);
  });

  it("is said on a batch row, and the engine's English sentence is not shown beside it", () => {
    const note = "Left out the labels of 2 columns ('sex', 'grade').";
    expect(batchRowMessages([report, leftOut], [], t, "survey.dta").map((message) => message.id)).toEqual(["labels-left-out"]);
    expect(backgroundFacts([note], [leftOut], t)).toEqual([]);
  });

  it.each(LANGS.map((language) => language.code))("counts the columns in %s", (lang) => {
    const local = makeTranslator(lang);
    const titles = [1, 2, 3, 11, 100].map((count) => doneMessages(survey, written([{ ...leftOut, count }]), "xlsx", local)[0]);
    expect(titles[2]?.title).toContain("3");
    expect(titles[3]?.title).toContain("11");
    expect(new Set(titles.map((message) => message?.title)).size).toBe(titles.length);
    for (const message of titles) expect(message?.body).toMatch(/Parquet.*Arrow/);
  });
});
