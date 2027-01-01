import type { DesktopInspection, Diagnostic, PdfPagePlacement, PdfPagePlan, PreviewBlock } from "../ipc.generated";
import { inspection } from "./inspection";

export const block = (kind: PreviewBlock["kind"], text: string, page: number | null = null, level: number | null = null): PreviewBlock => ({
  kind,
  text,
  level,
  page,
});

export const rasterized = (page: number): Diagnostic => ({
  code: "fidelity-loss",
  severity: "warning",
  location: { packagePart: null, page, slide: null, object: null },
  construct: "page",
  action: "rasterized",
  fidelityImpact: "non-editable-fallback",
  message: "image-only page",
});

export const reportPdf = (over: Partial<NonNullable<DesktopInspection["pdf"]>> = {}, blocks?: PreviewBlock[]): DesktopInspection =>
  inspection({
    format: "pdf",
    family: "document",
    fileBytes: 4096,
    previewBlocks: blocks ?? [
      block("heading", "Quarterly report", 1, 1),
      block("paragraph", "Sales rose.", 1),
      block("imagePage", "", 2),
      block("paragraph", "Totals follow.", 3),
    ],
    pdf: {
      pages: 5,
      positionedText: 20,
      tables: 3,
      images: 4,
      imageFallbackPages: 1,
      textPreview: "Quarterly report",
      diagnostics: [rasterized(2)],
      pdfTables: [
        { name: "Table 1", page: 1, rows: 3, columns: 3, confidence: "high", firstRows: [["a", "b", "c"]] },
        { name: "Table 2", page: 3, rows: 2, columns: 2, confidence: "high", firstRows: [["d", "e"]] },
        { name: "Table 3", page: 3, rows: 2, columns: 2, confidence: "low", firstRows: [["f", "g"]] },
      ],
      ...over,
    },
  });

export const notesDocx = (over: Partial<DesktopInspection> = {}): DesktopInspection =>
  inspection({
    format: "docx",
    family: "document",
    fileBytes: 4096,
    previewBlocks: [
      block("heading", "Q3 review notes", null, 1),
      block("paragraph", "Opening words."),
      block("listItem", "One", null, 1),
      block("listItem", "Two", null, 1),
      block("listItem", "Three", null, 1),
      block("tableRow", "a\tb\tc\td"),
      block("tableRow", "1\t2\t3\t4"),
      block("code", "let a = 1;"),
      block("code", "let b = 2;"),
      block("image", "A chart of sales"),
    ],
    document: {
      sections: 1,
      paragraphs: 64,
      runs: 80,
      headings: 9,
      tables: 1,
      images: 2,
      hyperlinks: 0,
      headerParagraphs: 0,
      footerParagraphs: 0,
      characters: 900,
      textPreview: "Q3 review notes",
      diagnostics: [],
    },
    ...over,
  });

export const placement = (over: Partial<PdfPagePlacement> = {}): PdfPagePlacement => ({
  frame: 0,
  sourceWidthPx: 800,
  sourceHeightPx: 1000,
  pageWidthPt: 595.28,
  pageHeightPt: 841.89,
  imageXPt: 56.69,
  imageYPt: 119.47,
  imageWidthPt: 481.9,
  imageHeightPt: 602.38,
  marginPt: 56.69,
  scale: 0.44,
  ...over,
});

export const PAGE_PLAN: PdfPagePlan = {
  totalPages: 4,
  pages: [
    placement({ frame: 0 }),
    placement({ frame: 1, imageYPt: 56.69, imageHeightPt: 728.51, scale: 1 }),
    placement({ frame: 2, pageWidthPt: 841.89, pageHeightPt: 595.28, imageYPt: 115.51, imageWidthPt: 728.51, imageHeightPt: 364.26, scale: 0.73 }),
    placement({ frame: 3, imageXPt: 260.14, imageYPt: 383.45, imageWidthPt: 75, imageHeightPt: 75, scale: 1 }),
  ],
};

export const scan = inspection({
  format: "tiff",
  family: "image",
  fileBytes: 4096,
  image: { width: 800, height: 1000, colorType: "RGB8", frames: 4 },
});
