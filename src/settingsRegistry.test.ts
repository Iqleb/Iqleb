import { describe, expect, it } from "vitest";
import { MESSAGES, makeTranslator } from "./i18n";
import type { DesktopInspection } from "./ipc.generated";
import contract from "./ipc.generated.ts?raw";
import { SETTINGS, defaultName, presetHolds, resetSettings, routeSettings, setByHand, type Setting, type SettingId } from "./settingsRegistry";
import { IMAGE_QUALITY_DEFAULT, ROW_GROUP_SIZE_DEFAULT, TARGETS, ZSTD_DEFAULT_LEVEL, targetsFor } from "./formats";
import { defaults, inspection, picture, streams } from "./testing/inspection";

const sources = Object.entries(
  import.meta.glob("./components/**/*.tsx", { query: "?raw", import: "default", eager: true }) as Record<string, string>,
)
  .filter(([path]) => !path.includes(".test."))
  .map(([, source]) => source)
  .join("\n");

const ARGS = {
  DialectArgs: "dialect",
  ImageArgs: "image",
  PdfArgs: "pdf",
  AudioArgs: "audio",
  VideoArgs: "video",
  DelimitedOutputArgs: "delimited",
  ConvertExtras: "extras",
};
const TOP_LEVEL = ["codec", "rowGroupSize", "sheet", "keepPartial"];

function ipcOptions(): string[] {
  const fields = Object.entries(ARGS).flatMap(([type, prefix]) => {
    const body = new RegExp(`export type ${type} = \\{([^}]*)\\}`).exec(contract)?.[1];
    expect(body, type).toBeDefined();
    return [...body!.matchAll(/(\w+)\??:/g)].map((field) => `${prefix}.${field[1]}`);
  });
  return [...fields, ...TOP_LEVEL];
}

type Verdict = SettingId | readonly SettingId[] | "desktop" | "left out" | "terminal";

const OPTIONS_MAP: [string, Verdict][] = [
  ["Separator", "separator"],
  ["Encoding", "encoding"],
  ["First line", "firstLine"],
  ["Quotes, escapes and comments", ["quote", "escape", "comment"]],
  ["Column widths", "fixedWidths"],
  ["Columns", "columnTypes"],
  ["Read every column as text", "columnTypes"],
  ["Read a column as", "columnTypes"],
  ["Column types", "desktop"],
  ["Sheets", "sheet"],
  ["SQLite tables", "sheet"],
  ["XML records", "sheet"],
  ["HTML tables", "sheet"],
  ["Frames", "parts"],
  ["Slides", "parts"],
  ["Fonts in the collection", "parts"],
  ["Streams", ["videoStream", "audioStream"]],
  ["Messages", "left out"],
  ["Page size", "pageSize"],
  ["Margin", "margin"],
  ["Orientation", "orientation"],
  ["Header row on every page", "repeatHeader"],
  ["One PDF per sheet", "pdfSheets"],
  ["Combine into one PDF", "desktop"],
  ["Convert to", "desktop"],
  ["Parquet: Compression", ["codec", "zstdLevel"]],
  ["Rows per group", "rowGroupSize"],
  ["Excel: Split into sheets", "split"],
  ["Text files: Header row", "outputHeader"],
  ["Text files: Line endings", "lineEnding"],
  ["Text files: Output separator", "outputDelimiter"],
  ["Text files: Compression", "left out"],
  ["JPEG: Quality", "quality"],
  ["JPEG: File size limit", "left out"],
  ["PNG: Compression", "pngPreset"],
  ["Slides: Resolution", "slideDpi"],
  ["SVG: Picture size", "svgSize"],
  ["SVG: Draw as", "left out"],
  ["Archives: Compression level", "archiveLevel"],
  ["Audio: Sample rate", "sampleRate"],
  ["Audio: Channels", "channels"],
  ["Audio: FLAC compression level", "flacLevel"],
  ["Audio: AU encoding", "auEncoding"],
  ["Target per kind", "desktop"],
  ["Options per route", "left out"],
  ["Save to", "saveTo"],
  ["Keep subfolders", "desktop"],
  ["If it exists", "ifExists"],
  ["Keep what was already written", "keepPartial"],
  ["Keep every pixel exactly", "lossless"],
  ["Convert on drop", "desktop"],
  ["--schema-file", "terminal"],
  ["--frame-rate", "terminal"],
  ["--from", "terminal"],
  ["--page", "terminal"],
  ["--combine -o app.ico", "terminal"],
  ["-o -", "terminal"],
  ["--fail-on-loss", "failOnLoss"],
  ["--jobs", "terminal"],
  ["--dry-run", "terminal"],
  ["--json", "terminal"],
];

const ids = SETTINGS.map((row) => row.id as string);
const drawn = SETTINGS.filter((row) => row.level !== "later");

describe("settings registry", () => {
  it("names every setting once", () => {
    expect(new Set(ids).size).toBe(ids.length);
  });

  it("holds every conversion option of the IPC contract in exactly one row", () => {
    const held = SETTINGS.flatMap((row) => row.ipc as readonly string[]);
    expect([...held].sort()).toEqual(ipcOptions().sort());
    expect(new Set(held).size).toBe(held.length);
  });

  it("gives every drawn row a label in each language and one renderer", () => {
    for (const row of drawn) {
      for (const messages of Object.values(MESSAGES)) expect(messages[row.label], row.id).toBeTruthy();
      expect(sources.match(new RegExp(`setting=(?:\\{[^}]*)?"${row.id}"`, "g")) ?? [], row.id).not.toHaveLength(0);
    }
  });

  it("explains every drawn row in each language and no other row", () => {
    for (const row of SETTINGS) expect("why" in row, row.id).toBe(row.level !== "later");
    for (const row of drawn) {
      for (const [lang, messages] of Object.entries(MESSAGES)) expect(messages[row.why], `${row.id} ${lang}`).toBeTruthy();
    }
    expect(new Set(drawn.map((row) => row.why)).size).toBe(drawn.length);
  });

  it("draws no control for a row without one", () => {
    for (const row of SETTINGS.filter((row) => row.level === "later")) {
      expect("label" in row, row.id).toBe(false);
      expect(sources).not.toContain(`setting="${row.id}"`);
    }
  });

  it("starts every flag with two dashes", () => {
    for (const row of SETTINGS) for (const flag of row.flags) expect(flag, row.id).toMatch(/^--[a-z][a-z-]+$/);
  });
});

describe("Options map", () => {
  it("gives every board row one verdict", () => {
    const rows = OPTIONS_MAP.map(([row]) => row);
    expect(new Set(rows).size).toBe(rows.length);
    for (const [row, verdict] of OPTIONS_MAP) {
      if (verdict === "desktop" || verdict === "left out" || verdict === "terminal") continue;
      for (const id of [verdict].flat()) expect(ids, row).toContain(id);
    }
  });
});

describe("route settings", () => {
  const rows = (info: Parameters<typeof inspection>[0], target: string, codec = "snappy") =>
    routeSettings(inspection(info), target, { allSheets: false, allFrames: false, codec }).map((row) => row.id);

  it("lists what the route can set, in registry order", () => {
    expect(rows({ format: "csv" }, "parquet")).toEqual([
      "separator",
      "encoding",
      "firstLine",
      "quote",
      "escape",
      "comment",
      "columnTypes",
      "codec",
      "rowGroupSize",
    ]);
    expect(rows({ format: "csv" }, "parquet", "zstd")).toContain("zstdLevel");
    expect(rows({ format: "png", family: "image", image: picture }, "jpg")).toEqual(["quality", "lossless"]);
    expect(rows({ format: "jpeg", family: "image", image: picture }, "png")).toEqual(["pngPreset", "lossless"]);
    expect(rows({ format: "tiff", family: "image", image: picture }, "pdf")).toEqual(["pageSize", "margin"]);
    expect(rows({ format: "wav", family: "audio" }, "flac")).toContain("flacLevel");
    expect(rows({ format: "mov", family: "video", video: streams("video", "audio", "audio") }, "m4a")).toEqual(["audioStream", "stripMetadata"]);
    const twoOfEach: Partial<DesktopInspection> = { format: "mov", family: "video", video: streams("video", "video", "audio", "audio") };
    expect(rows(twoOfEach, "mkv")).toEqual(["videoStream", "audioStream", "stripMetadata"]);
    expect(rows(twoOfEach, "m4a")).toEqual(["audioStream", "stripMetadata"]);
  });

  it("offers a choice about camera and location data only where the new file can hold it", () => {
    for (const target of ["jpg", "png", "webp", "ico", "pdf"]) {
      expect(rows({ format: "png", family: "image", image: picture }, target), target).not.toContain("stripMetadata");
    }
    const film: Partial<DesktopInspection> = { format: "mov", family: "video", video: streams("video", "audio") };
    for (const target of ["mp4", "mov", "mkv", "webm", "m4a", "flac"]) expect(rows(film, target), target).toContain("stripMetadata");
    for (const target of ["wav", "aiff", "caf", "au"]) expect(rows(film, target), target).not.toContain("stripMetadata");
    expect(rows({ format: "wav", family: "audio" }, "flac")).not.toContain("stripMetadata");
  });

  it("offers none for the sound of a WebM film, which is always written anew without such data", () => {
    const film: Partial<DesktopInspection> = { format: "webm", family: "video", video: streams("video", "audio") };
    expect(["mp4", "mkv", "m4a", "flac"].filter((target) => rows(film, target).includes("stripMetadata"))).toEqual(["mp4", "mkv"]);
  });

  it.each<[DesktopInspection["format"], string, boolean]>([
    ["pdf", "docx", true],
    ["docx", "odt", true],
    ["docx", "epub", true],
    ["mbox", "html", true],
    ["odp", "pptx", true],
    ["docx", "markdown", false],
    ["pdf", "xlsx", false],
    ["odp", "pdf", false],
    ["markdown", "docx", false],
    ["asciidoc", "docx", false],
    ["rst", "html", false],
    ["plaintext", "epub", false],
  ])("offers it for the photos in a document only where they go along: %s to %s", (format, target, offered) => {
    expect(rows({ format, family: format === "odp" ? "presentation" : "document" }, target).includes("stripMetadata")).toBe(offered);
  });

  it("offers that choice for every kind of film that can hold such data", () => {
    const films = (Object.keys(TARGETS) as DesktopInspection["format"][]).filter((format) => targetsFor(format).includes("mkv") || format === "mkv");
    const offered = films.filter((format) => rows({ format, family: "video", video: streams("video", "audio") }, format === "mp4" ? "mov" : "mp4").includes("stripMetadata"));
    expect(films).toEqual(expect.arrayContaining(["mp4", "mov", "mkv", "webm", "m4v", "threegp", "threeg2", "mpegts", "mpegps"]));
    expect(films.filter((format) => !offered.includes(format))).toEqual(["mpegts", "mpegps"]);
  });

  it("is empty for a fixed route", () => {
    expect(rows({ format: "docx", family: "document" }, "markdown")).toEqual([]);
  });
});

describe("hand-set settings", () => {
  it("finds what differs from the defaults and puts it back", () => {
    const all = SETTINGS.map((row) => row.id);
    expect(setByHand(all, defaults())).toEqual([]);
    const changed = defaults({
      codec: "zstd",
      pdf: { ...defaults().pdf, pageSize: "a4", marginMm: 10 },
      audio: { ...defaults().audio, flacLevel: 8 },
    });
    expect(setByHand(all, changed)).toEqual(["pageSize", "margin", "codec", "flacLevel"]);
    expect(setByHand(["codec"], changed)).toEqual(["codec"]);
    expect(resetSettings(["pageSize", "margin", "codec", "flacLevel"], changed)).toEqual(defaults());
    expect(resetSettings(["codec"], changed).pdf.pageSize).toBe("a4");
  });

  it("tracks every row a route can draw, and puts each one back on its own", () => {
    const changed = defaults({
      codec: "zstd",
      zstdLevel: String(ZSTD_DEFAULT_LEVEL + 1),
      rowGroupSize: String(ROW_GROUP_SIZE_DEFAULT * 2),
      image: { quality: IMAGE_QUALITY_DEFAULT - 5, lossless: true, stripMetadata: false, pngPreset: "smallest", svgSize: "64" },
      pdf: { pageSize: "a4", marginMm: 10, orientation: "landscape", repeatHeader: false, sheets: "separate" },
      audio: { quality: "small", sampleRate: 22_050, channels: 1, flacLevel: 8, auEncoding: "alaw" },
      dialect: { delimiter: ";", encoding: "windows-1256", noHeader: true, quote: "'", escape: "\\", comment: "#", fixedWidths: "4,8", allStrings: true },
      video: { videoStream: 1, audioStream: 2 },
      columnTypes: [{ name: "id", readAs: "int64" }],
      htmlTables: true,
      sheet: "Second",
      parts: true,
      keepPartial: true,
      split: { by: "rows" },
    });
    const route = drawn.filter((row) => row.group !== "saving").map((row) => row.id);
    expect(setByHand(route, changed)).toEqual(route);
    for (const id of route) {
      const back = resetSettings([id], changed);
      expect(setByHand(route, back), id).toEqual(route.filter((other) => other !== id));
    }
    expect(resetSettings(route, changed)).toEqual(defaults());
  });

  it("counts reading every column as text as set by hand only against the default for the route", () => {
    const text = { ...defaults().dialect, allStrings: true };
    expect(setByHand(["columnTypes"], defaults({ dialect: text, textByDefault: true }))).toEqual([]);
    expect(setByHand(["columnTypes"], defaults({ textByDefault: true }))).toEqual(["columnTypes"]);
    expect(resetSettings(["columnTypes"], defaults({ textByDefault: true })).dialect.allStrings).toBe(true);
  });

  it("counts it as set by hand under no column layout, which makes every table text", () => {
    const cut = (fixedWidths: string, allStrings: boolean) =>
      setByHand(["columnTypes"], defaults({ dialect: { ...defaults().dialect, fixedWidths, allStrings } }));
    expect([cut("3,4", false), cut("3,4", true)]).toEqual([[], []]);
    expect(cut(" ", true)).toEqual(["columnTypes"]);
  });

  it("puts back the choice a column layout hides when the layout is reset, so that one Reset is enough", () => {
    const ids = ["fixedWidths", "columnTypes"] as const;
    const cut = defaults({ dialect: { ...defaults().dialect, fixedWidths: "3,4", allStrings: true } });
    expect(setByHand(ids, cut)).toEqual(["fixedWidths"]);
    expect(resetSettings(setByHand(ids, cut), cut)).toEqual(defaults());
    const uncut = defaults({ dialect: { ...defaults().dialect, allStrings: true } });
    expect(resetSettings(["fixedWidths"], uncut)).toEqual(uncut);
  });

  it("does not count a column layout of only spaces", () => {
    expect(setByHand(["fixedWidths"], defaults({ dialect: { ...defaults().dialect, fixedWidths: " " } }))).toEqual([]);
  });

  it("says that a preset holds nothing of the camera data setting", () => {
    expect([presetHolds([]), presetHolds(["stripMetadata"]), presetHolds(["stripMetadata", "codec"])]).toEqual([false, false, true]);
  });

  it("counts a column set by hand as a hand-set Column types row, and reset clears the list", () => {
    const one = defaults({ columnTypes: [{ name: "id", readAs: "text" }] });
    expect(setByHand(["columnTypes"], one)).toEqual(["columnTypes"]);
    expect(resetSettings(["columnTypes"], one)).toEqual(defaults());
  });
});

describe("default names", () => {
  const names: [SettingId, string][] = [
    ["separator", "detected from the file"],
    ["encoding", "detected from the file"],
    ["firstLine", "Off"],
    ["quote", '"'],
    ["escape", "doubled quotes"],
    ["comment", "none"],
    ["fixedWidths", "none"],
    ["columnTypes", "Detected"],
    ["htmlTables", "Off"],
    ["sheet", "the first one"],
    ["parts", "Off"],
    ["videoStream", "the first one"],
    ["audioStream", "the first one"],
    ["pageSize", "Original (the image’s own size)"],
    ["margin", "no margin"],
    ["orientation", "Automatic (landscape when the columns are wider than a portrait page)"],
    ["repeatHeader", "On"],
    ["pdfSheets", "All sheets in one PDF, each starting on a new page under its name"],
    ["codec", "snappy"],
    ["zstdLevel", "3"],
    ["rowGroupSize", "122880"],
    ["split", "One sheet"],
    ["quality", "90"],
    ["pngPreset", "Fast, larger file"],
    ["stripMetadata", "On"],
    ["svgSize", "its own size"],
    ["audioQuality", "Codec default"],
    ["sampleRate", "Keep the source"],
    ["channels", "Keep the source"],
    ["flacLevel", "5"],
    ["auEncoding", "PCM"],
    ["saveTo", "Next to the original"],
    ["ifExists", "Add a number"],
    ["keepPartial", "Off"],
    ["lossless", "Off"],
  ];

  it.each(names)("names the default of %s", (id, name) => {
    expect(defaultName(id, makeTranslator("en"))).toBe(name);
  });

  it("covers every drawn row", () => {
    expect(names.map(([id]) => id).sort()).toEqual(drawn.map((row) => row.id).sort());
  });
});

describe("CLI flags of the settings rows", () => {
  it("gives every row the engine reads a flag of iqleb convert", async () => {
    const { convertOptions } = (await import("./testing/commandLines.json")).default;
    for (const row of SETTINGS as readonly Setting[]) {
      if (row.ipc.length > 0) expect(row.flags.length, row.id).toBeGreaterThan(0);
      for (const flag of row.flags) expect(convertOptions, `${row.id} ${flag}`).toContain(flag);
    }
  });
});
