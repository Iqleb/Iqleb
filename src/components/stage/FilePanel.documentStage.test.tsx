import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ calls: [] as string[] }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string) => {
    host.calls.push(cmd);
    return Promise.resolve(null);
  },
}));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: () => Promise.resolve("0.1.0") }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    setTitle: () => Promise.resolve(),
    isMaximized: () => Promise.resolve(false),
    onResized: () => Promise.resolve(() => {}),
  }),
}));

import { COMMAND_INSPECT_FILE, type DesktopInspection, type PreviewBlock } from "../../ipc.generated";
import { inspection } from "../../testing/inspection";
import { PHASES } from "../../testing/stagePanels";
import { captionItems } from "../../testing/stagePreview";
import { readyPhase, tableStage } from "../../testing/tableViews";

beforeEach(() => {
  host.calls.length = 0;
});
afterEach(cleanup);

const block = (kind: PreviewBlock["kind"], text: string, page: number | null = null): PreviewBlock => ({ kind, text, level: null, page });
const report = (imageFallbackPages = 1): DesktopInspection =>
  inspection({
    format: "pdf",
    family: "document",
    previewBlocks: [block("paragraph", "Intro", 1), block("imagePage", "", 2), block("paragraph", "End", 3)],
    pdf: {
      pages: 3,
      positionedText: 20,
      tables: 2,
      images: 0,
      imageFallbackPages,
      textPreview: "Intro End",
      diagnostics: [],
      pdfTables: [
        { name: "Table 1", page: 1, rows: 1, columns: 2, confidence: "high", firstRows: [["a", "b"]] },
        { name: "Table 2", page: 3, rows: 1, columns: 2, confidence: "low", firstRows: [["c", "d"]] },
      ],
    },
  });
const stage = (info: DesktopInspection, target: string) => tableStage(readyPhase(info, "/d/report.pdf"), { target });
const marks = () => [...document.querySelectorAll(".filestage .kv__mark")].map((mark) => mark.textContent);
const inspects = () => host.calls.filter((cmd) => cmd === COMMAND_INSPECT_FILE).length;

describe("a PDF on the stage", () => {
  it("marks its one scanned page for Word, where the notice above Convert states the same", () => {
    render(stage(report(), "docx"));
    expect(marks()).toEqual(["Stays a picture"]);
    expect(document.querySelector(".reading__scanned")!.textContent).toContain("Page 2 is a scanned image");
    expect(captionItems()).toEqual(["The whole file, as it was read"]);
  });

  it("draws no mark when no page is a scan", () => {
    const info = report(0);
    info.previewBlocks = [block("paragraph", "Intro", 1)];
    render(stage(info, "docx"));
    expect(marks()).toEqual([]);
  });

  it("swaps between its reading view and its tables with the target, without reading the file again", () => {
    const info = report();
    const view = render(stage(info, "docx"));
    const before = inspects();
    expect(document.querySelector(".document-preview")).not.toBeNull();
    view.rerender(stage(info, "xlsx"));
    expect(document.querySelector(".document-preview")).toBeNull();
    expect(screen.getByRole("region", { name: "Tables of report.pdf" })).toBeTruthy();
    expect(marks()).toEqual(["Low confidence"]);
    view.rerender(stage(info, "csv"));
    expect(document.querySelectorAll(".pdftables__table")).toHaveLength(2);
    view.rerender(stage(info, "docx"));
    expect(document.querySelector(".pdftables")).toBeNull();
    expect(document.querySelector(".document-preview")).not.toBeNull();
    expect(inspects()).toBe(before);
  });

  it("says no tables were found for a table target when the engine found none", () => {
    const info = report();
    info.pdf = { ...info.pdf!, tables: 0, pdfTables: undefined };
    render(stage(info, "xlsx"));
    expect(screen.getByText("No tables were found in this PDF")).toBeTruthy();
    expect(document.querySelector(".filestage table")).toBeNull();
  });

  it("calls a table target chosen, not remembered, when the engine found no table", async () => {
    const routes = { pdf: { to: "xlsx", updatedAt: 1 } };
    const info = report();
    const view = render(tableStage(readyPhase(info, "/d/report.pdf"), { target: "xlsx", routes }));
    fireEvent.mouseEnter(document.querySelector(".targetlist__button")!.parentElement!);
    const says = (text: string) => waitFor(() => expect(document.querySelector(".tooltip")?.textContent).toBe(text), { timeout: 3_000 });
    await says("Remembered for PDF");
    view.rerender(tableStage(readyPhase({ ...info, pdf: { ...info.pdf!, tables: 0 } }, "/d/report.pdf"), { target: "xlsx", routes }));
    await says("You chose XLSX. PDF’s usual counterpart is DOCX.");
  });

  it("shows the written file read back, without the tables view or marks, once converted", () => {
    const written = inspection({ format: "xlsx", columns: [], sample: [] });
    render(tableStage({ ...PHASES.done, path: "/d/report.pdf", info: report(), to: "xlsx", readBack: written }, { target: "xlsx" }));
    expect(document.querySelector(".pdftables")).toBeNull();
    expect(marks()).toEqual([]);
  });
});
