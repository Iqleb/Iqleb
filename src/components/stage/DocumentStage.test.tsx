import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { DesktopInspection, PreviewBlock } from "../../ipc.generated";
import { inspection } from "../../testing/inspection";
import { Stage } from "../../testing/stagePanels";
import { captionItems } from "../../testing/stagePreview";
import { DocumentStage } from "./DocumentStage";

afterEach(cleanup);

const block = (kind: PreviewBlock["kind"], text: string, page: number | null = null): PreviewBlock => ({ kind, text, level: null, page });
const SCANNED = [{ id: "pdf-scanned" }];

const report = (over: Partial<DesktopInspection> = {}) =>
  inspection({
    format: "pdf",
    family: "document",
    previewBlocks: [block("paragraph", "Intro", 1), block("imagePage", "", 2), block("paragraph", "End", 3)],
    pdf: {
      pages: 3,
      positionedText: 20,
      tables: 1,
      images: 0,
      imageFallbackPages: 1,
      textPreview: "",
      diagnostics: [],
      pdfTables: [{ name: "Table 1", page: 1, rows: 1, columns: 2, confidence: "high", firstRows: [["a", "b"]] }],
    },
    ...over,
  });
const letter = (over: Partial<DesktopInspection> = {}) =>
  inspection({ format: "docx", family: "document", previewBlocks: [block("paragraph", "Dear all"), block("image", "Logo")], ...over });

function show(info: DesktopInspection, target: string, notices: { id: string }[] = [], before = true) {
  return render(
    <Stage>
      <DocumentStage info={info} name="report.pdf" text="" target={target} notices={notices} before={before} />
    </Stage>,
  );
}
const marks = () => [...document.querySelectorAll(".kv__mark")].map((mark) => mark.textContent);

describe("the document stage", () => {
  it("marks the one scanned page of a PDF going to Word, and nothing else", () => {
    show(report(), "docx", SCANNED);
    expect(marks()).toEqual(["Stays a picture"]);
    expect(document.querySelector(".reading__scanned .kv__mark")).not.toBeNull();
  });

  it("draws no mark the notice above Convert does not state", () => {
    show(report(), "docx", []);
    expect(marks()).toEqual([]);
  });

  it("marks a picture left out of plain text only when the notice says so", () => {
    show(letter(), "plain-text", [{ id: "plain-text" }]);
    expect(marks()).toEqual(["Picture left out"]);
    cleanup();
    show(letter(), "plain-text", []);
    expect(marks()).toEqual([]);
    cleanup();
    show(letter(), "markdown", [{ id: "plain-text" }]);
    expect(marks()).toEqual([]);
  });

  it("shows the tables of a PDF for a table target and its reading view for a document target, from one inspection", () => {
    const info = report();
    const view = show(info, "docx", SCANNED);
    expect(document.querySelector(".document-preview")).not.toBeNull();
    expect(document.querySelector(".pdftables")).toBeNull();
    view.rerender(
      <Stage>
        <DocumentStage info={info} name="report.pdf" text="" target="xlsx" notices={SCANNED} before />
      </Stage>,
    );
    expect(document.querySelector(".document-preview")).toBeNull();
    expect(screen.getByRole("region", { name: "Tables of report.pdf" })).toBeTruthy();
    view.rerender(
      <Stage>
        <DocumentStage info={info} name="report.pdf" text="" target="docx" notices={SCANNED} before />
      </Stage>,
    );
    expect(document.querySelector(".pdftables")).toBeNull();
    expect(marks()).toEqual(["Stays a picture"]);
  });

  it("keeps the reading view for a document that is not a PDF, whatever the target", () => {
    show(letter(), "csv");
    expect(document.querySelector(".document-preview")).not.toBeNull();
  });

  it("captions the view as the whole file, or as its first part when the engine cut the preview", () => {
    show(letter(), "markdown");
    expect(captionItems()).toEqual(["The whole file, as it was read"]);
    cleanup();
    show(letter({ previewTruncated: true }), "markdown");
    expect(captionItems()).toEqual(["The first part of the file, as it was read"]);
    cleanup();
    show(report({ previewTruncated: true }), "docx");
    expect(captionItems()).toEqual(["The first pages, as they were read"]);
    cleanup();
    show(report({ previewTruncated: false }), "docx");
    expect(captionItems()).toEqual(["The whole file, as it was read"]);
  });

  it("draws no caption and no mark for the file read back after converting, or when nothing was drawn", () => {
    show(report(), "docx", SCANNED, false);
    expect(captionItems()).toEqual([]);
    expect(marks()).toEqual([]);
    cleanup();
    show(letter({ previewBlocks: [] }), "markdown");
    expect(captionItems()).toEqual([]);
    expect(document.querySelector(".document-preview")).toBeNull();
  });
});
