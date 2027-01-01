import { describe, expect, it } from "vitest";
import { LANGS, makeTranslator } from "./i18n";
import type { DesktopInspection } from "./ipc.generated";
import { planName, planParts } from "./plan";
import type { SettingValues } from "./settingsRegistry";
import { defaults, inspection, picture, streams } from "./testing/inspection";

const en = makeTranslator("en");
const pdf = { pages: 3, textPreview: "" } as DesktopInspection["pdf"];
const deck = { slides: 3 } as DesktopInspection["presentation"];
const wide = { slides: 3, slideWidthEmu: 12_192_000, slideHeightEmu: 6_858_000 } as DesktopInspection["presentation"];
const font = { members: 2 } as DesktopInspection["font"];
const movie = streams("video", "audio", "audio");

type Row = [string, Partial<DesktopInspection>, string, Partial<SettingValues>, string[], boolean?];

const ROWS: Row[] = [
  ["PDF to DOCX", { format: "pdf", family: "document", pdf }, "docx", {}, ["Editable text, not the page layout"]],
  ["PDF to Markdown", { format: "pdf", family: "document", pdf }, "markdown", {}, ["Text and structure, not the page layout"]],
  ["PDF to XLSX", { format: "pdf", family: "document", pdf }, "xlsx", {}, ["A text-only sheet for each table"]],
  ["PDF to CSV", { format: "pdf", family: "document", pdf }, "csv", {}, ["The first table, as text"]],
  ["Markdown to DOCX", { format: "markdown", family: "document" }, "docx", {}, ["Word styles on US Letter pages"]],
  ["document to document", { format: "docx", family: "document" }, "html", {}, ["Text and structure"]],
  ["image to WEBP, every pixel kept", { format: "jpeg", family: "image", image: picture }, "webp", { image: { ...defaults().image, lossless: true } }, ["Lossless"]],
  ["image to JPG", { format: "png", family: "image", image: picture }, "jpg", {}, ["Quality 90"]],
  ["image to GIF", { format: "png", family: "image", image: picture }, "gif", {}, ["256 colours"]],
  ["image to ICO", { format: "png", family: "image", image: picture }, "ico", {}, []],
  [
    "image to PDF",
    { format: "tiff", family: "image", image: picture },
    "pdf",
    { pdf: { ...defaults().pdf, pageSize: "a4" } },
    ["A4", "No margin"],
  ],
  [
    "table to PDF",
    { format: "csv" },
    "pdf",
    { pdf: { ...defaults().pdf, pageSize: "letter", marginMm: 10, orientation: "landscape" } },
    ["US Letter", "10 mm margin", "Landscape"],
  ],
  ["SVG to PNG", { format: "svg", family: "image", image: picture }, "png", { image: { ...defaults().image, svgSize: "2x" } }, ["Size 2x"]],
  ["table to Parquet", { format: "csv" }, "parquet", { codec: "zstd" }, ["zstd compression"]],
  ["table to Parquet, uncompressed", { format: "csv" }, "parquet", { codec: "none" }, ["No compression"]],
  ["table to XLSX", { format: "csv" }, "xlsx", {}, []],
  ["deck to PNG", { format: "pptx", family: "presentation", presentation: deck }, "png", {}, []],
  ["deck to PDF", { format: "pptx", family: "presentation", presentation: deck }, "pdf", {}, ["One page for each slide"]],
  ["deck to PPTX", { format: "odp", family: "presentation", presentation: deck }, "pptx", {}, ["Slides kept as slides"]],
  ["audio to FLAC", { format: "wav", family: "audio" }, "flac", {}, ["FLAC level 5"]],
  ["audio to WAV", { format: "flac", family: "audio" }, "wav", {}, ["Uncompressed"]],
  ["audio to AU", { format: "wav", family: "audio" }, "au", { audio: { ...defaults().audio, sampleRate: 16_000, auEncoding: "mulaw" } }, ["µ-law"]],
  ["audio to M4A", { format: "wav", family: "audio" }, "m4a", {}, []],
  [
    "video to audio",
    { format: "mov", family: "video", video: movie },
    "m4a",
    { video: { videoStream: null, audioStream: 2 } },
    ["Stream 2"],
  ],
  ["video to container", { format: "mov", family: "video", video: movie }, "mkv", {}, ["Copied, not re-encoded"]],
  ["captions, encoding chosen", { format: "srt", family: "subtitle" }, "vtt", { dialect: { ...defaults().dialect, encoding: "windows-1252" } }, ["Read as Windows-1252"]],
  ["captions", { format: "srt", family: "subtitle" }, "vtt", {}, []],
  ["archive to TAR", { format: "zip", family: "archive" }, "tar", {}, ["Not compressed"]],
  ["archive to ZIP", { format: "tar", family: "archive" }, "zip", {}, ["Compression level 6"]],
  ["archive to TAR.GZ", { format: "zip", family: "archive" }, "tar.gz", {}, ["Compression level 6"]],
  ["comic archive to PDF", { format: "cbz", family: "archive" }, "pdf", {}, ["One page for each picture"]],
  ["font to WOFF2", { format: "ttf", family: "font", font: { members: 1 } as DesktopInspection["font"] }, "woff2", {}, ["Outlines unchanged"]],
  ["font collection, every member", { format: "ttc", family: "font", font }, "woff2", {}, ["Every font in the collection"], true],
  ["model to STL", { format: "obj", family: "model" }, "stl", {}, ["Binary STL"]],
  ["model to PLY", { format: "obj", family: "model" }, "ply", {}, ["Binary PLY"]],
  ["model to OBJ", { format: "stl", family: "model" }, "obj", {}, ["OBJ text"]],
  ["image to WEBP", { format: "jpeg", family: "image", image: picture }, "webp", {}, []],
  ["image to JPG, every pixel asked for", { format: "png", family: "image", image: picture }, "jpg", { image: { ...defaults().image, lossless: true } }, ["Quality 90"]],
  ["table to PDF, default page", { format: "csv" }, "pdf", {}, ["A4", "No margin"]],
  ["image to PDF, default page", { format: "tiff", family: "image", image: picture }, "pdf", {}, ["Each page at its own size", "No margin"]],
  ["sized deck to PDF", { format: "pptx", family: "presentation", presentation: wide }, "pdf", {}, ["One 339 × 191 mm page for each slide"]],
  ["sized deck to PPTX", { format: "odp", family: "presentation", presentation: wide }, "pptx", {}, ["Slides kept as 339 × 191 mm slides"]],
  ["archive to 7z", { format: "zip", family: "archive" }, "7z", {}, ["Compression level 5"]],
  ["archive to TAR.ZST", { format: "zip", family: "archive" }, "tar.zst", {}, ["Compression level 3"]],
  ["PDF to ODS", { format: "pdf", family: "document", pdf }, "ods", {}, ["A text-only sheet for each table"]],
  ["PDF tables to JSON, every table", { format: "pdf", family: "document", pdf }, "json", { sheet: "\u0000all" }, ["Tables as text"]],
  ["PDF table chosen", { format: "pdf", family: "document", pdf }, "xlsx", { sheet: "p2-t1" }, ["A text-only sheet for each table"]],
  ["PDF table chosen, to ODS", { format: "pdf", family: "document", pdf }, "ods", { sheet: "p2-t1" }, ["The chosen table, as text"]],
  ["table to XLSX, types set per column", { format: "csv" }, "xlsx", { columnTypes: [{ name: "id", readAs: "text" }] }, ["Types set per column"]],
  ["video that keeps its camera and place", { format: "mov", family: "video", video: movie }, "mkv", { image: { ...defaults().image, stripMetadata: false } }, ["Copied, not re-encoded", "Camera and location data kept"]],
  ["video to WAV, which holds no such data", { format: "mov", family: "video", video: streams("video", "audio") }, "wav", { image: { ...defaults().image, stripMetadata: false } }, ["Uncompressed"]],
  ["picture, which never carries such data", { format: "png", family: "image", image: picture }, "webp", { image: { ...defaults().image, stripMetadata: false } }, []],
  ["document that keeps the camera and place of its photos", { format: "docx", family: "document" }, "odt", { image: { ...defaults().image, stripMetadata: false } }, ["Text and structure", "Camera and location data kept"]],
  ["document to Markdown, which holds no photos", { format: "docx", family: "document" }, "markdown", { image: { ...defaults().image, stripMetadata: false } }, ["Text and structure"]],
  ["comic archive to PDF", { format: "cb7", family: "archive" }, "pdf", {}, ["One page for each picture"]],
  ["table to XLSX, on more sheets", { format: "csv" }, "xlsx", { split: { by: "rows" } }, ["New sheet when one is full"]],
  ["table to XLSX, by column", { format: "csv" }, "xlsx", { split: { by: "column", column: "city" } }, ["One sheet per city"]],
  ["table to XLSX, column not chosen", { format: "csv" }, "xlsx", { split: { by: "column", column: null } }, []],
  ["table to CSV, split kept for Excel", { format: "csv" }, "csv", { split: { by: "rows" } }, []],
];

const parts = ([, info, target, values, , allFrames = false]: Row, t = en) =>
  planParts({ ...defaults(values), info: inspection(info), target, allFrames }, t);

describe("plan words", () => {
  it.each(ROWS)("%s", (...row) => {
    expect(parts(row).map((part) => part.text)).toEqual(row[4]);
  });

  it.each<[string, Partial<DesktopInspection>, string, Partial<SettingValues["audio"]>, [string, boolean][]]>([
    ["WAV, resampled to one channel", { format: "flac", family: "audio" }, "wav", { sampleRate: 16_000, channels: 1 }, [["Uncompressed", false], ["16,000 Hz", true], ["Mono", true]]],
    ["FLAC, two channels", { format: "wav", family: "audio" }, "flac", { channels: 2 }, [["FLAC level 5", false], ["Stereo", true]]],
  ])("names a sample rate and channels that will be applied, as set by hand: %s", (name, info, target, audio, said) => {
    expect(parts([name, info, target, { audio: { ...defaults().audio, ...audio } }, []]).map((part) => [part.text, part.set])).toEqual(said);
  });

  it("says every route in every language, part for part", () => {
    for (const { code: lang } of LANGS) {
      const t = makeTranslator(lang);
      for (const row of ROWS) {
        const said = parts(row, t);
        expect(said.map((part) => part.id), `${lang} ${row[0]}`).toEqual(parts(row).map((part) => part.id));
        for (const part of said) expect(`${part.text}${part.said}`, `${lang} ${row[0]}`).toMatch(/^[^{}]+$/);
      }
    }
  });

  it("marks only what differs from the defaults as set by hand", () => {
    const set = (row: Row) => parts(row).map((part) => part.set);
    expect(set(ROWS[10])).toEqual([true, false]);
    expect(set(ROWS[11])).toEqual([true, true, true]);
    expect(set(ROWS[13])).toEqual([true]);
    expect(set(ROWS[7])).toEqual([false]);
    expect(set(ROWS[19])).toEqual([false]);
    expect(set(ROWS[23])).toEqual([true]);
    expect(set(ROWS[38])).toEqual([false, false]);
  });
});

describe("plan words for decks, archives and PDF tables", () => {
  const words = (row: string) =>
    LANGS.map(({ code }) => [code, parts(ROWS.find(([name]) => name === row)!, makeTranslator(code))[0].text]);

  it.each([
    ["sized deck to PDF", ["One 339 × 191 mm page for each slide", "صفحة \u2068\u2068339 × 191\u2069 مم\u2069 لكل شريحة", "Una página de 339 × 191 mm por diapositiva", "Une page de 339 × 191 mm par diapositive"]],
    ["archive to ZIP", ["Compression level 6", "مستوى الضغط \u20686\u2069", "Nivel de compresión 6", "Niveau de compression 6"]],
    ["PDF to CSV", ["The first table, as text", "الجدول الأول كنص", "La primera tabla, como texto", "Le premier tableau, en texte"]],
  ])("%s", (row, expected) => {
    const said = Object.fromEntries(words(row));
    expect([said.en, said.ar, said.es, said.fr]).toEqual(expected);
  });
});

describe("plan line name", () => {
  it("reads the settings, then where the file is saved", () => {
    expect(planName(parts(ROWS[10]), true, en)).toBe(
      "Settings: A4 (set by you), no margin, next to the original. Change them",
    );
    expect(planName(parts(ROWS[13]), true, en)).toBe(
      "Settings: zstd compression (set by you), next to the original. Change them",
    );
  });

  it("says what a fixed route writes", () => {
    expect(planName(parts(ROWS[6]), false, en)).toBe("Written lossless, next to the original. Change where it is saved");
    expect(planName(parts(ROWS[0]), false, en)).toBe(
      "Written as editable text, not the page layout, next to the original. Change where it is saved",
    );
    expect(planName(parts(ROWS[4]), false, en)).toBe(
      "Written as Word styles on US Letter pages, next to the original. Change where it is saved",
    );
  });

  it("falls back to the destination alone", () => {
    expect(planName([], false, en)).toBe("Saved next to the original. Change the settings");
  });
});
