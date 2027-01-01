import { describe, expect, it } from "vitest";
import { makeTranslator } from "../../i18n";
import type { DesktopInspection } from "../../ipc.generated";
import { inspection } from "../../testing/inspection";
import { PAGE_PLAN, block, notesDocx, reportPdf, scan } from "../../testing/outlineFixtures";
import { FAMILY_FIXTURES, captions, collection, deck, sound, typeface } from "../../testing/stageFixtures";
import { familyOutline, scannedPages, type FamilyOutline, type OutlineSource } from "./outlines";

const t = makeTranslator("en");
const rows = (outline: FamilyOutline | null) =>
  outline!.rows.map((row) => [row.name, row.note ?? "", row.warn ? "!" : "", row.target ?? ""].join("|"));
const of = (surface: Parameters<typeof familyOutline>[0], info: DesktopInspection, source: Partial<OutlineSource> = {}) =>
  familyOutline(surface, info, { held: null, target: "pdf", ...source }, t);

const CASES: [string, FamilyOutline | null, { kind: string; count?: number; rows: string[] }][] = [
  [
    "a PDF lists every page, the tables found on it and the scanned page",
    of("document", reportPdf(), { held: "reading", target: "docx" }),
    { kind: "pages", count: 5, rows: ["Page 1|1 table||item-0", "Page 2|Picture|!|item-3", "Page 3|2 tables||item-4", "Page 4|||", "Page 5|||"] },
  ],
  [
    "a PDF going to a table format points each page at its first table",
    of("document", reportPdf(), { held: "tables", target: "xlsx" }),
    { kind: "pages", count: 5, rows: ["Page 1|1 table||table-0", "Page 2|Picture|!|", "Page 3|2 tables||table-1", "Page 4|||", "Page 5|||"] },
  ],
  [
    "a document lists its headings by their text, then lists, tables, code and pictures with their sizes",
    of("document", notesDocx(), { held: "reading", target: "plain-text", pictureLeftOut: true }),
    {
      kind: "outline",
      count: 5,
      rows: ["Q3 review notes|||item-0", "List|3 items||item-2", "Table|2 × 4||item-3", "Code|2 lines||item-4", "Picture|Left out|!|item-5"],
    },
  ],
  [
    "a picture going to PDF lists the pages of the plan with how each one sits",
    of("paper", scan, { held: "paper", plan: PAGE_PLAN, original: false }),
    { kind: "pages", count: 4, rows: ["Page 1|Scaled to 44%||page-1", "Page 2|Fills the page||page-2", "Page 3|Landscape||page-3", "Page 4|Its own size||page-4"] },
  ],
  [
    "a deck lists every slide, the chart slides marked and the hidden ones named",
    of("preview", inspection({ format: "pptx", family: "presentation", presentation: deck({ slides: 7, hiddenSlides: [7], unsupported: [{ kind: "chart", count: 1, slides: [5] }] }) }), { held: "list" }),
    { kind: "slides", count: 7, rows: ["Slide 1|||slide-1", "Slide 2|||slide-2", "Slide 3|||slide-3", "Slide 4|||slide-4", "Slide 5|Chart|!|slide-5", "Slide 6|||slide-6", "Slide 7|Hidden||slide-7"] },
  ],
  [
    "a video lists its streams with the codec and the language",
    of("preview", FAMILY_FIXTURES.video, { held: "list", target: "mp4" }),
    { kind: "streams", count: 3, rows: ["Video 1|h264||row-0", "Audio 1|aac · English||row-1", "Audio 2|aac||row-2"] },
  ],
  [
    "a sound file lists its one stream with the codec",
    of("preview", FAMILY_FIXTURES.audio, { held: "list", target: "flac" }),
    { kind: "streams", count: 1, rows: ["Audio 1|PCM 24-bit||row-0"] },
  ],
  [
    "captions list each construct with its count, marked when the target drops it",
    of(
      "preview",
      inspection({
        format: "vtt",
        family: "subtitle",
        subtitle: captions({
          markup: [
            { key: "italic", label: "italic spans", count: 12 },
            { key: "cue-settings", label: "cue settings", count: 3 },
          ],
          timing: [{ key: "overlap", label: "overlapping cues", count: 2 }],
        }),
      }),
      { held: null, target: "srt" },
    ),
    { kind: "cues", count: 486, rows: ["italic spans|12||", `${t("captionConstructCueSettings")}|3|!|`, "overlapping cues|2||"] },
  ],
  [
    "an archive lists its top-level entries with their file counts",
    of("preview", FAMILY_FIXTURES.archive, { held: "list", target: "tar" }),
    { kind: "folders", count: 4, rows: ["docs/|12 files||row-0", "src/|1,500 files||row-1", "tests/|400 files||row-2", "assets/|79 files||row-3"] },
  ],
  [
    "a font collection lists its families with their styles",
    of("preview", inspection({ format: "ttc", family: "font", font: collection() }), { held: "list", target: "ttf" }),
    { kind: "families", count: 4, rows: ["Noto Sans|Regular||row-0", "Noto Sans|Bold||row-1", "Noto Serif|Regular||row-2", "Noto Serif|Italic||row-3"] },
  ],
  [
    "one font is read as key and value",
    of("preview", inspection({ format: "otf", family: "font", font: typeface({ variable: true }) }), { held: "list", target: "ttf" }),
    { kind: "font", rows: ["Family|Amiri||", "Style|Bold||", "Outlines|CFF||", "Glyphs|1,320||", `${t("fontVariable")}|${t("fontVariableYes")}||`] },
  ],
  [
    "a model gives its triangles, groups and materials",
    of("preview", FAMILY_FIXTURES.model, { held: "list", target: "stl" }),
    { kind: "model", rows: ["Triangles|212,440||", "Groups|3||", "Materials|2||"] },
  ],
];

describe("the outline of each family", () => {
  it.each(CASES)("%s", (_name, outline, expected) => {
    expect(outline!.kind).toBe(expected.kind);
    expect(outline!.count).toBe(expected.count);
    expect(rows(outline)).toEqual(expected.rows);
  });

  it("gives key and value, not rows, for one font and for a model", () => {
    expect(of("preview", FAMILY_FIXTURES.font)!.facts).toBe(true);
    expect(of("preview", FAMILY_FIXTURES.model)!.facts).toBe(true);
    expect(of("preview", FAMILY_FIXTURES.archive)!.facts).toBeUndefined();
  });

  it("gives a row no target when the preview does not hold it", () => {
    for (const info of [FAMILY_FIXTURES.video, FAMILY_FIXTURES.audio, FAMILY_FIXTURES.archive, FAMILY_FIXTURES.presentation]) {
      expect(of("preview", info, { held: null })!.rows.every((row) => row.target === undefined)).toBe(true);
    }
    expect(of("document", reportPdf(), { held: null })!.rows.every((row) => row.target === undefined)).toBe(true);
    expect(of("document", notesDocx(), { held: null })!.rows.every((row) => row.target === undefined)).toBe(true);
    expect(of("paper", scan, { held: null, plan: PAGE_PLAN })!.rows.every((row) => row.target === undefined)).toBe(true);
  });

  it("says Only text and times for captions with nothing but cues", () => {
    const outline = of("preview", FAMILY_FIXTURES.subtitle, { target: "vtt" })!;
    expect(outline.rows).toEqual([]);
    expect(outline.empty).toBe("Only text and times");
    expect(outline.count).toBe(486);
  });

  it("keeps the engine's own label for a caption construct it has no wording for", () => {
    const info = inspection({ format: "ass", family: "subtitle", subtitle: captions({ markup: [{ key: "new-thing", label: "new things", count: 1 }] }) });
    expect(rows(of("preview", info, { target: "srt" }))).toEqual(["new things|1||"]);
  });

  it("marks a picture as left out only when the notice of the conversion says so", () => {
    const marked = (pictureLeftOut: boolean) => of("document", notesDocx(), { held: "reading", pictureLeftOut })!.rows.at(-1);
    expect(marked(false)).toEqual({ name: "Picture", target: "item-5" });
    expect(marked(true)).toEqual({ name: "Picture", note: "Left out", warn: true, target: "item-5" });
  });

  it("has no outline for a document with nothing to list, an archive without its entries or a picture without a plan", () => {
    expect(of("document", notesDocx({ previewBlocks: [block("paragraph", "Only words.")] }))).toBeNull();
    expect(of("preview", inspection({ format: "zip", family: "archive", archive: { ...FAMILY_FIXTURES.archive.archive!, topLevelEntries: undefined } }))).toBeNull();
    expect(of("paper", scan, { plan: null })).toBeNull();
    expect(of(null, FAMILY_FIXTURES.audio)).toBeNull();
  });

  it("points a page of a one-page preview at its first block, and a page outside the preview nowhere", () => {
    const single = reportPdf({ pages: 3, pdfTables: [], tables: 0, diagnostics: [], imageFallbackPages: 0 }, [block("paragraph", "Only page one.", 1)]);
    expect(rows(of("document", single, { held: "reading" }))).toEqual(["Page 1|||item-0", "Page 2|||", "Page 3|||"]);
  });

  it("leads no page anywhere that only a picture without words is on", () => {
    const pictureOnly = reportPdf({ pages: 2, pdfTables: [], tables: 0, diagnostics: [], imageFallbackPages: 0 }, [
      block("paragraph", "Page one.", 1),
      block("image", "", 2),
    ]);
    expect(rows(of("document", pictureOnly, { held: "reading" }))).toEqual(["Page 1|||item-0", "Page 2|||"]);
  });

  it("writes one slash after a folder name the archive already ends with one", () => {
    const entries = [{ name: "docs/", directory: true, files: 2, bytes: 10 }];
    const info = inspection({ format: "zip", family: "archive", archive: { ...FAMILY_FIXTURES.archive.archive!, topLevelEntries: entries } });
    expect(rows(of("preview", info, { held: "list" }))).toEqual(["docs/|2 files||row-0"]);
  });

  it("reads the scanned pages from the rasterized diagnostics and the scanned blocks of the preview", () => {
    expect(scannedPages(reportPdf())).toEqual([2]);
    expect(scannedPages(reportPdf({ diagnostics: [] }))).toEqual([2]);
    expect(scannedPages(reportPdf({}, []))).toEqual([2]);
    expect(scannedPages(reportPdf({ diagnostics: [] }, []))).toEqual([]);
    expect(scannedPages(notesDocx())).toEqual([]);
  });

  it("counts the pages of the whole plan when only the first are planned", () => {
    expect(of("paper", scan, { held: "paper", plan: { ...PAGE_PLAN, totalPages: 900, truncated: true } })!.count).toBe(900);
  });

  it("names a sound stream without a bit depth by its codec alone", () => {
    const info = inspection({ format: "mp3", family: "audio", audio: sound({ codec: "MP3", bitDepth: null, lossy: true }) });
    expect(rows(of("preview", info, { held: "list" }))).toEqual(["Audio 1|MP3||row-0"]);
  });

  it("keeps an Arabic stream note that starts with a codec name in right-to-left order", () => {
    const ar = makeTranslator("ar");
    const notes = (info: DesktopInspection) => familyOutline("preview", info, { held: "list", target: "wav" }, ar)!.rows.map((row) => row.note);
    const audio = (over: Parameters<typeof sound>[0]) => inspection({ format: "flac", family: "audio", audio: sound(over) });
    expect(notes(audio({ codec: "FLAC", bitDepth: 16 }))).toEqual(["\u2067\u2066FLAC\u2069 16 بت\u2069"]);
    expect(notes(audio({ codec: "MP3", bitDepth: null }))).toEqual(["MP3"]);
    expect(notes(FAMILY_FIXTURES.video)).toEqual(["h264", "\u2067\u2068aac\u2069 · \u2068الإنجليزية\u2069\u2069", "aac"]);
  });
});
