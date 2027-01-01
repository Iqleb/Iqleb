import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));

import { whatChanged } from "../../beforeConvert";
import { LANGS, errorBody, errorTitle, makeTranslator, type Lang } from "../../i18n";
import type { BatchFileOutcome, ConvertOutcome, Diagnostic, DocumentConversionReport, NoteDetail, NoteKind, PlannedFile } from "../../ipc.generated";
import { PLAN, folderPlan, ok, ready, running } from "../../testing/folderPlan";
import { inspection, picture } from "../../testing/inspection";
import { Stage } from "../../testing/stagePanels";
import { ONE_PDF, openPlan, type PlanPhase } from "./model";

afterEach(cleanup);

const note = (kind: NoteKind, over: Partial<NoteDetail> = {}): NoteDetail => ({ kind, key: null, columns: [], count: null, ...over });
const noted = (input: string, ...noteDetails: NoteDetail[]): BatchFileOutcome => ({ ...ok(input), noteDetails });
const ROUNDED = note("integerPrecision", { columns: ["id"], count: 3 });
const READ_AS = note("detectedEncoding", { key: "Windows-1252" });
const WHITE = note("transparencyFlattened");

const file = (name: string, format: PlannedFile["format"], family: PlannedFile["family"]): PlannedFile => ({ path: `/d/shoot/${name}`, rel: name, bytes: 4, format, family });
const plan = (files: PlannedFile[], kinds: Record<string, string>): PlanPhase => ({ ...openPlan("/d/shoot", { root: "/d/shoot", files }, {}), kinds });
const TO_JPG = plan([file("a.png", "png", "image"), file("b.png", "png", "image")], { png: "jpg" });
const TO_XLSX = plan([file("a.csv", "csv", "tabular"), file("b.csv", "csv", "tabular")], { csv: "xlsx" });

const finished = (phase: PlanPhase, results: BatchFileOutcome[], lang: Lang = "en") =>
  render(<Stage lang={lang}>{folderPlan(running(phase, results, true))}</Stage>);

const row = (name: string) => screen.getByText(name, { selector: "th .plan__path" }).closest("tr")!;
const line = (root: HTMLElement) => within(root).getByRole("note", { name: "What changed" });
const said = (root: HTMLElement) =>
  [...root.querySelectorAll<HTMLElement>(".nline__row")].map((each) => [each.dataset.tone, each.querySelector(".nline__title")!.textContent]);
const proof = () => document.querySelector(".bar__proof")!.textContent;

describe("what a finished file of a folder run changed", () => {
  it.each(LANGS.map(({ code }) => code))("is a loss under its result in the words of a single file in %s", (lang) => {
    const t = makeTranslator(lang);
    const lossy = noted("/d/shoot/a.png", WHITE);
    finished(TO_JPG, [lossy, ok("/d/shoot/b.png")], lang);
    const [single] = whatChanged(
      { info: inspection({ format: "png", family: "image", image: picture }), target: "jpg", allFrames: false },
      { rows: 0, inputBytes: 1, outputBytes: 1, outputPath: "/d/a.jpg", durationMs: 1, noteDetails: lossy.noteDetails } satisfies ConvertOutcome,
      t,
    );
    const changed = within(row("a.png")).getByRole("note", { name: t("changedTitle") });
    expect(said(changed)).toEqual([["loss", single.title]]);
    expect(changed.textContent).toContain(single.body);
    expect(within(row("b.png")).queryByRole("note")).toBeNull();
  });

  it("sends to the settings of this folder for another encoding", () => {
    finished(TO_XLSX, [noted("/d/shoot/a.csv", READ_AS), noted("/d/shoot/b.csv", READ_AS)]);
    expect(line(row("a.csv")).textContent).toContain("pick another encoding in Settings for this folder.");
    fireEvent.click(document.querySelector(".plan__changed [data-count]")!);
    expect(screen.getByRole("dialog").textContent).toContain("pick another encoding in Settings for this folder.");
  });

  it("says why the one PDF of the pictures was not written", () => {
    const pictures = { ...TO_JPG, kinds: { png: "pdf" }, combine: true, together: ["/d/shoot/a.png", "/d/shoot/b.png"] };
    const error = { kind: "write-failed", message: "", fields: { path: "a.pdf", detail: "disk full", detailTag: "foreign" } };
    finished(pictures, [{ index: 0, input: ONE_PDF, ok: false, error }]);
    const one = document.querySelector("[data-one-pdf] .plan__problem")!;
    expect([...one.children].map((part) => part.textContent)).toEqual([errorTitle(makeTranslator("en"), error.kind, error.fields), errorBody(makeTranslator("en"), error)]);
  });

  it("names a loss before anything else that changed", () => {
    finished(TO_XLSX, [noted("/d/shoot/a.csv", READ_AS, ROUNDED), noted("/d/shoot/b.csv", READ_AS)]);
    expect(said(line(row("a.csv")))).toEqual([["loss", "3 integers were rounded"]]);
    fireEvent.click(within(line(row("a.csv"))).getByRole("button", { name: "1 more change" }));
    expect(said(line(row("a.csv")))).toEqual([
      ["loss", "3 integers were rounded"],
      ["note", "Read as Windows-1252"],
    ]);
    expect(said(line(row("b.csv")))).toEqual([["note", "Read as Windows-1252"]]);
  });

  it("names what a document lost by its reason", () => {
    const drawing: Diagnostic = {
      code: "unsupported-content",
      severity: "warning",
      location: { packagePart: null, page: null, slide: null, object: null },
      construct: "drawing",
      action: "omitted",
      fidelityImpact: "partial-content",
      message: "A drawing was left out.",
      reason: { id: "docx-drawing-omitted", params: {} },
    };
    const document: DocumentConversionReport = { pages: null, fallbackPages: 0, fidelity: "markdown-semantic-editable", diagnostics: [drawing] };
    finished(plan([file("a.docx", "docx", "document")], { docx: "markdown" }), [{ ...ok("/d/shoot/a.docx"), document }]);
    expect(said(line(row("a.docx")))).toEqual([["loss", "Drawings left out"]]);
  });

  it("is shown for the one PDF made of every picture", () => {
    const together = ["/d/shoot/a.png", "/d/shoot/b.png"];
    finished({ ...TO_JPG, kinds: { png: "pdf" }, combine: true, together }, [noted(ONE_PDF, note("frameChosen", { count: 4 }))]);
    expect(said(line(document.querySelector<HTMLElement>("[data-one-pdf]")!))).toEqual([["loss", "Only the first of 4 frames was converted"]]);
  });

  it.each(["audioResampled", "videoStreamsDropped", "geodataDropped", "comicEntriesIgnored"] as const)("marks %s as a loss", (kind) => {
    finished(TO_XLSX, [noted("/d/shoot/a.csv", note(kind, { count: 2 })), ok("/d/shoot/b.csv")]);
    expect(said(line(row("a.csv")))).toEqual([["loss", expect.any(String)]]);
  });
});

describe("the finished bar of a folder run", () => {
  const all = (...changed: BatchFileOutcome[]) =>
    PLAN.files.filter((each) => each.format).map((each) => changed.find((one) => one.input === each.path) ?? ok(each.path));

  it("counts the files that lost something and lists each change once with its files, also for closed kinds", () => {
    finished(ready(), all(noted("/d/shoot/a.csv", ROUNDED), noted("/d/shoot/b.csv", READ_AS, ROUNDED), noted("/d/shoot/c.csv", READ_AS)));
    expect(screen.queryByText("a.csv")).toBeNull();
    const token = screen.getByRole("button", { name: "What changed: 2 files lost something" });
    expect(token.textContent).toBe("2 files lost something");
    expect(token.dataset.tone).toBe("loss");
    fireEvent.click(token);
    const list = screen.getByRole("dialog", { name: "What changed: 2 notices" });
    expect(within(list).getByRole("heading").textContent).toBe("What changed");
    expect(
      [...list.querySelectorAll<HTMLElement>(".npop__list > li")].map((each) => [
        each.dataset.tone,
        each.querySelector("b")!.lastChild!.textContent,
        [...each.querySelectorAll("ul li")].map((name) => name.textContent),
      ]),
    ).toEqual([
      ["loss", "3 integers were rounded", ["a.csv", "b.csv"]],
      ["note", "Read as Windows-1252", ["b.csv", "c.csv"]],
    ]);
  });

  it("names what was only noted, and counts no loss, when every file kept its content", () => {
    finished(ready(), all(noted("/d/shoot/a.csv", READ_AS)));
    const token = screen.getByRole("button", { name: "What changed: Read as Windows-1252" });
    expect(token.dataset.tone).toBe("note");
    expect(document.querySelector(".bar")!.textContent).not.toContain("lost");
  });

  it("adds no words when nothing changed", () => {
    finished(ready(), all());
    expect(proof()).toContain("5 files written");
    expect(proof()).not.toContain("lost");
    expect(screen.queryByRole("note")).toBeNull();
    expect(screen.queryByRole("button", { name: /^What changed/ })).toBeNull();
  });
});
