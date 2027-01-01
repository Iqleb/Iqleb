import type { ConvertOutcome, DesktopInspection } from "../../ipc.generated";
import { inspection } from "../../testing/inspection";

export { DEFAULT_PDF_OPTIONS as PDF_DEFAULTS } from "../../state";

export const WORKBOOK: DesktopInspection = inspection({
  format: "xlsx",
  rowCount: 3,
  sheetNames: ["Alpha", "Beta"],
  statsScope: { source: "scan", rows: 3, complete: true },
  fileBytes: 2048,
});

export const PRINTED: ConvertOutcome = {
  outputPath: "C:/data/book.pdf",
  durationMs: 1,
  rows: 6,
  notes: [],
  noteDetails: [],
  inputBytes: 2048,
  outputBytes: 9000,
  document: { pages: 2, fallbackPages: 0, fidelity: "table-pages", diagnostics: [] },
};
