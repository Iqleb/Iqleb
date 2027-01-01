import { describe, expect, it } from "vitest";
import { makeTranslator } from "../../i18n";
import type { BatchFileOutcome, FolderPlan, NoteDetail, NoteKind } from "../../ipc.generated";
import { cancelled, ok, running } from "../../testing/folderPlan";
import { detailLines } from "../bar/Notices";
import { ONE_PDF, openPlan } from "./model";
import { planChanges } from "./planChanges";

const t = makeTranslator("en");
const plan = (format: "csv" | "gif", ...rels: string[]): FolderPlan => ({
  root: "/d/in",
  files: rels.map((rel) => ({ path: `/d/in/${rel}`, rel, bytes: 1, format, family: format === "csv" ? "tabular" : "image" })),
});
const noted = (rel: string, ...details: [NoteKind, number][]): BatchFileOutcome => ({
  ...ok(rel === ONE_PDF ? rel : `/d/in/${rel}`),
  noteDetails: details.map(([kind, count]): NoteDetail => ({ kind, key: null, columns: ["a"], count })),
});
const tables = (...results: BatchFileOutcome[]) =>
  planChanges(running({ ...openPlan("/d/in", plan("csv", "a.csv", "b.csv", "c.csv"), {}), kinds: { csv: "xlsx" } }, results, true), t);

describe("what a finished folder run changed", () => {
  it("keeps the changes of one kind together and puts losses first", () => {
    const { changed } = tables(noted("a.csv", ["typeRecovery", 1], ["integerPrecision", 3], ["emptyStringsAsNull", 2]), noted("b.csv", ["integerPrecision", 5]), noted("c.csv", ["integerPrecision", 3]));
    expect(changed.map(({ title, details, tone }) => [title, details, tone])).toEqual([
      ["3 integers were rounded", ["a.csv", "c.csv"], "loss"],
      ["5 integers were rounded", ["b.csv"], "loss"],
      ["2 empty strings became null", ["a.csv"], "loss"],
      ["1 column was read as text", ["a.csv"], "note"],
    ]);
    expect(new Set(changed.map(({ id }) => id)).size).toBe(4);
  });

  it("counts a file once however much it lost, and only files that were written", () => {
    const failed: BatchFileOutcome = { ...noted("b.csv", ["integerPrecision", 5]), ok: false, outputPath: undefined };
    expect(tables(noted("a.csv", ["integerPrecision", 3], ["emptyStringsAsNull", 2]), failed, cancelled("/d/in/c.csv")).lossy).toBe(1);
    expect(tables(noted("a.csv", ["typeRecovery", 1])).lossy).toBe(0);
  });

  it("explains a change only where every file has the same explanation", () => {
    const removed = (line: number): BatchFileOutcome["document"] => ({
      pages: null, fallbackPages: 0, fidelity: "html-semantic-readable",
      diagnostics: [{ code: "unsupported-content", severity: "warning", location: { packagePart: null, page: null, slide: null, object: null }, construct: "control character U+000B", action: "omitted", fidelityImpact: "partial-content", message: "", reason: { id: "text-control-removed-at-line", params: { codePoint: "U+000B", count: 2, line, column: 4 } } }],
    });
    const run = (...lines: number[]) => tables(...lines.map((line, i) => ({ ...ok(`/d/in/${"abc"[i]}.csv`), document: removed(line) }))).changed;
    expect(run(3)[0].body).toMatch(/line 3/);
    expect(run(3, 3)).toMatchObject([{ body: run(3)[0].body, details: ["a.csv", "b.csv"] }]);
    expect(run(3, 9)).toMatchObject([{ body: undefined, details: ["a.csv", "b.csv"] }]);
  });

  it("puts a loss of a later file before what was only noted for the first", () => {
    const { changed } = tables(noted("a.csv", ["typeRecovery", 1]), noted("b.csv", ["integerPrecision", 5]));
    expect(changed.map(({ tone }) => tone)).toEqual(["loss", "note"]);
  });

  it("counts the losses of the parts of a run that came before Convert the rest or a retry", () => {
    const phase = running({ ...openPlan("/d/in", plan("csv", "a.csv", "b.csv"), {}), kinds: { csv: "xlsx" } }, [noted("b.csv", ["integerPrecision", 5])], true);
    const { lossy, changed } = planChanges({ ...phase, kept: [noted("a.csv", ["integerPrecision", 3])] }, t);
    expect(lossy).toBe(2);
    expect(changed.map(({ details }) => details)).toEqual([["a.csv"], ["b.csv"]]);
  });

  it("names a file in a deep folder by its own name, and the one PDF by what it is", () => {
    const deep = "exports/2024/january/raw measurements/station-07.gif";
    const long = "quarterly-figures-of-every-branch-with-corrections-Q1.gif";
    const phase = { ...openPlan("/d/in", plan("gif", deep, long, "b.gif"), {}), kinds: { gif: "pdf" } };
    const alone = planChanges(running(phase, [noted(deep, ["frameChosen", 4]), noted(long, ["frameChosen", 4])], true), t);
    expect(detailLines(alone.changed[0], t)).toEqual(["…/raw measurements/station-07.gif", long]);
    const together = planChanges(running({ ...phase, combine: true, together: [`/d/in/${deep}`, "/d/in/b.gif"] }, [noted(ONE_PDF, ["frameChosen", 4])], true), t);
    expect(together).toMatchObject({ lossy: 1, changed: [{ details: ["One PDF"] }] });
  });
});
