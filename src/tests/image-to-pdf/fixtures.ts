import type { ConvertOutcome } from "../../ipc.generated";

export { DEFAULT_PDF_OPTIONS as PDF_DEFAULTS } from "../../state";

export const IMAGES = ["C:/pics/a.png", "C:/pics/b.jpg", "C:/pics/c.gif"];

export const COMBINED: ConvertOutcome = {
  outputPath: "C:/pics/a-combined.pdf",
  durationMs: 1,
  rows: 0,
  notes: [],
  noteDetails: [],
  inputBytes: 3000,
  outputBytes: 4000,
  document: { pages: 3, fallbackPages: 0, fidelity: "image-pages", diagnostics: [] },
};
