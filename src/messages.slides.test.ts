import { describe, expect, it } from "vitest";
import { outcomeChanges } from "./beforeConvert";
import { LANGS, makeTranslator } from "./i18n";
import type { NoteDetail } from "./ipc.generated";
import { doneMessages } from "./messages";
import { inspection } from "./testing/inspection";

const t = makeTranslator("en");
const detail = (kind: NoteDetail["kind"]): NoteDetail => ({ kind, key: null, columns: [], count: 2 });
const details = [detail("slideObjectsUnsupported"), detail("slideContentNotDrawn")];
const done = (target: string, lang = t) =>
  doneMessages(inspection({ format: "odp" }), { rows: 0, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: `/d/deck.${target}`, noteDetails: details }, target, lang);
const said = (messages: { title: string; body?: string }[]) => messages.map(({ title, body }) => `${title}. ${body}`);

describe("what a presentation loses", () => {
  it("is drawn as grey boxes in a PDF", () => {
    expect(said(done("pdf"))).toEqual([
      "Some objects were drawn as placeholders. Charts, SmartArt, media and similar objects appear as grey boxes labelled with their kind.",
      "Some slide content is not drawn. Animations, transitions, speaker notes and unsupported fills are not drawn.",
    ]);
  });

  it("is left out of a PPTX, for one file and in a folder", () => {
    const sentences = [
      "Some objects were left out. Charts, SmartArt, media and similar objects are not in the PPTX.",
      "Some slide content was left out. Animations, transitions, speaker notes and unsupported fills are not in the PPTX.",
    ];
    expect(said(done("pptx"))).toEqual(sentences);
    const outcome = { index: 0, input: "/d/deck.odp", ok: true, rows: 0, bytes: 1, outputPath: "/d/deck.pptx", noteDetails: details };
    expect(said(outcomeChanges(outcome, "pptx", t))).toEqual(sentences);
  });

  it("is told apart in every language", () => {
    for (const { code } of LANGS) {
      const own = makeTranslator(code);
      expect(done("pptx", own).map(({ body }) => body?.includes("PPTX")), code).toEqual([true, true]);
      expect(done("pdf", own).map(({ body }) => body?.includes("PPTX")), code).toEqual([false, false]);
    }
  });
});
