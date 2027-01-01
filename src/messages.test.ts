import { describe, expect, it, vi } from "vitest";
import ipcSource from "./ipc.generated.ts?raw";
import { LANGS, MESSAGES, interpolate, makeTranslator, pluralForms, type Lang, type TKey } from "./i18n";
import type { ConvertOutcome, DesktopInspection, Diagnostic, NoteDetail, NoteKind } from "./ipc.generated";
import {
  NOTICE_BODY_KEYS,
  NOTICE_TITLE_KEYS,
  XLSX_MAX_DATA_ROWS,
  backgroundFacts,
  batchRowMessages,
  columnFlags,
  dataMessages,
  diagnosticMessages,
  doneMessages,
  foundMessages,
  railMessages,
  unexplainedNotes,
} from "./messages";

const t = makeTranslator("en");

const SEPARATOR_KEYS: TKey[] = ["separatorTabs", "separatorSemicolons", "separatorPipes", "separatorCommas"];

function info(over: Partial<DesktopInspection> = {}): DesktopInspection {
  return {
    format: "csv",
    family: "tabular",
    columns: [],
    rowCount: 10,
    sample: [],
    sheetNames: [],
    looksNonTabular: false,
    suggestedDelimiter: null,
    notes: [],
    statsScope: { source: "scan", rows: 10, complete: true },
    fileBytes: null,
    noteDetails: [],
    previewBlocks: [],
    image: null,
    document: null,
    pdf: null,
    ...over,
  };
}

function diagnostic(over: Partial<Diagnostic> = {}): Diagnostic {
  return {
    code: "unsupported-content",
    severity: "warning",
    location: { packagePart: null, page: null, slide: null, object: null },
    construct: "tracked change",
    action: "omitted",
    fidelityImpact: "partial-content",
    message: "Tracked changes were omitted.",
    ...over,
  };
}

function detail(over: Partial<NoteDetail> & Pick<NoteDetail, "kind">): NoteDetail {
  return { key: null, columns: [], count: null, ...over };
}

function pdf(imageFallbackPages: number, diagnostics: Diagnostic[] = []): DesktopInspection["pdf"] {
  return { pages: 3, positionedText: 1, tables: 0, images: 0, imageFallbackPages, textPreview: "", diagnostics };
}

const ids = (messages: { id: string }[]) => messages.map((message) => message.id);

describe("notice copy budget", () => {
  for (const { code } of LANGS) {
    const table = MESSAGES[code];
    const local = makeTranslator(code);
    const params = {
      count: "1,204",
      name: SEPARATOR_KEYS.map((key) => table[key]).reduce((a, b) => (b.length > a.length ? b : a)),
      own: SEPARATOR_KEYS.map((key) => table[key]).reduce((a, b) => (b.length > a.length ? b : a)),
      option: local("allFrames"),
      key: "orders",
      rows: "10,000",
      max: "1,048,575",
      place: local("inspect"),
      n: "1,204",
    };
    const forms = (key: TKey) => [...(pluralForms(table[key])?.values() ?? [table[key]])].map((form) => interpolate(form, params));

    it(`keeps every ${code} title within 45 characters`, () => {
      for (const key of [...NOTICE_TITLE_KEYS, "noticeSeparatorAction" as TKey, "showAllNotices" as TKey]) {
        for (const form of forms(key)) expect([...form].length, `${key}: ${form}`).toBeLessThanOrEqual(45);
      }
    });

    it(`keeps every ${code} sentence within 90 characters`, () => {
      for (const key of [...NOTICE_BODY_KEYS, "columnReadAsText" as TKey, "columnEmptyObjects" as TKey]) {
        for (const form of forms(key)) expect([...form].length, `${key}: ${form}`).toBeLessThanOrEqual(90);
      }
    });
  }
});

describe("diagnosticMessages", () => {
  it("groups diagnostics by action, most serious first, with page details", () => {
    const messages = diagnosticMessages(
      [
        diagnostic({ action: "flattened", construct: "table", message: "Borders dropped.", location: { packagePart: null, page: 2, slide: null, object: null } }),
        diagnostic(),
        diagnostic({ action: "refused", construct: "macro", message: "Scripts are never kept." }),
        diagnostic({ action: "flattened", construct: "shape", message: "Fill dropped." }),
      ],
      t,
    );
    expect(ids(messages)).toEqual(["diagnostic-refused", "diagnostic-omitted", "diagnostic-flattened"]);
    expect(messages[2].title).toBe("2 items lose their formatting");
    expect(messages[2].details).toEqual(["Page 2 · table: Borders dropped.", "shape: Fill dropped."]);
  });

  it("leaves out the actions the caller already explains", () => {
    expect(diagnosticMessages([diagnostic({ action: "flattened" })], t, new Set(["flattened"]))).toEqual([]);
  });
});

describe("railMessages", () => {
  it("explains a PDF to Word conversion once, without repeating rasterized pages", () => {
    const page = diagnostic({ action: "rasterized", construct: "page", message: "Scanned.", location: { packagePart: null, page: 3, slide: null, object: null } });
    const messages = railMessages(info({ format: "pdf", family: "document", pdf: pdf(1, [page]) }), "docx", false, t);
    expect(ids(messages)).toEqual(["pdf-reflow", "pdf-scanned"]);
    expect(messages[1].title).toBe("1 page is a scanned image");
    expect(messages[1].details).toEqual(["Page 3 · page: Scanned."]);
  });

  it("keeps rasterized items when no page fell back to an image", () => {
    const figure = diagnostic({ action: "rasterized", construct: "chart", message: "Drawn as an image." });
    const messages = railMessages(info({ format: "pdf", family: "document", pdf: pdf(0, [figure]) }), "docx", false, t);
    expect(ids(messages)).toEqual(["pdf-reflow", "diagnostic-rasterized"]);
  });

  it("folds formatting losses into the plain-text notice", () => {
    const document = { sections: 1, paragraphs: 1, runs: 1, headings: 0, tables: 0, images: 0, hyperlinks: 0, headerParagraphs: 0, footerParagraphs: 0, characters: 1, textPreview: "", diagnostics: [diagnostic({ action: "flattened" }), diagnostic()] };
    expect(ids(railMessages(info({ format: "docx", family: "document", document }), "plain-text", false, t))).toEqual(["plain-text", "diagnostic-omitted"]);
  });

  it("warns about transparency only for a JPG target with an alpha channel", () => {
    const image = { width: 4, height: 4, colorType: "Rgba8", frames: 1 };
    expect(ids(railMessages(info({ format: "png", family: "image", image }), "jpg", false, t))).toEqual(["transparency"]);
    expect(railMessages(info({ format: "png", family: "image", image }), "webp", false, t)).toEqual([]);
    expect(railMessages(info({ format: "png", family: "image", image: { ...image, colorType: "Rgb8" } }), "jpg", false, t)).toEqual([]);
  });

  it("names the all-frames option until it is ticked", () => {
    const image = { width: 4, height: 4, colorType: "Rgb8", frames: 12 };
    const [frames] = railMessages(info({ format: "gif", family: "image", image }), "png", false, t);
    expect(frames.title).toBe("This image has 12 frames");
    expect(frames.body).toContain(t("allFrames"));
    expect(railMessages(info({ format: "gif", family: "image", image }), "png", true, t)).toEqual([]);
  });

  it("warns when the rows cannot fit one Excel sheet", () => {
    expect(railMessages(info({ rowCount: XLSX_MAX_DATA_ROWS }), "xlsx", false, t)).toEqual([]);
    const [rows] = railMessages(info({ rowCount: XLSX_MAX_DATA_ROWS + 1 }), "xlsx", false, t);
    expect(rows.body).toBe("Excel holds up to 1,048,575 rows. This file has 1,048,576.");
    expect(railMessages(info({ rowCount: XLSX_MAX_DATA_ROWS + 1 }), "parquet", false, t)).toEqual([]);
  });
});

describe("dataMessages", () => {
  it("says the file was read with the detected separator and offers the extension's one", () => {
    const readWith = vi.fn();
    const [separator] = dataMessages(info({ suggestedDelimiter: "\\t" }), t, readWith);
    expect(separator.title).toBe("Read with tabs as the separator");
    expect(separator.body).toBeUndefined();
    expect(separator.action!.label).toBe("Read it with commas");
    separator.action!.run();
    expect(readWith).toHaveBeenCalledWith(",");
  });

  it("offers a .tsv its tab and a .psv its pipe", () => {
    const readWith = vi.fn();
    dataMessages(info({ format: "tsv", suggestedDelimiter: "," }), t, readWith)[0].action!.run();
    dataMessages(info({ format: "psv", suggestedDelimiter: ";" }), t, readWith)[0].action!.run();
    expect(readWith.mock.calls).toEqual([["\\t"], ["|"]]);
  });

  it("names the sheet shown when the first sheet was empty", () => {
    const [skipped] = dataMessages(info({ inspectedSheet: "Data", skippedEmptySheet: "Sheet" }), t, () => {});
    expect(skipped.id).toBe("empty-first-sheet");
    expect(skipped.title).toBe("A blank first sheet was skipped");
    expect(skipped.body).toBe("Showing Data, the first sheet with data.");
    expect(ids(dataMessages(info({ inspectedSheet: "Data" }), t, () => {}))).toEqual([]);
  });

  it("says when the file may not be a table", () => {
    expect(ids(dataMessages(info({ looksNonTabular: true }), t, () => {}))).toEqual(["not-a-table"]);
  });

  it("lists columns read as text with the row where the type changed", () => {
    const [found] = dataMessages(info({ noteDetails: [detail({ kind: "typeRecovery", columns: ["zip", "id"], count: 10000 })] }), t, () => {});
    expect(found.title).toBe("2 columns were read as text");
    expect(found.body).toContain("row 10,000");
    expect(found.details).toEqual(["zip", "id"]);
  });
});

describe("column flags and facts", () => {
  it("flags each affected column", () => {
    const flags = columnFlags([detail({ kind: "typeRecovery", columns: ["zip"] }), detail({ kind: "emptyObjects", columns: ["meta"] })], t);
    expect(flags.get("zip")).toBe(t("columnReadAsText"));
    expect(flags.get("meta")).toBe(t("columnEmptyObjects"));
  });

  it("keeps background facts and drops what a notice already says", () => {
    const facts = backgroundFacts(
      ["wrapper", "frames", "recovery", "unknown"],
      [detail({ kind: "jsonWrapper", key: "orders" }), detail({ kind: "multiFrame", count: 3 }), detail({ kind: "typeRecovery", columns: ["a"] })],
      t,
    );
    expect(facts).toEqual(["Rows come from the “orders” list, the largest in the file.", "unknown"]);
  });

  it.each(LANGS.map((language) => language.code))("writes the number of deleted records into the sentence (%s)", (lang) => {
    const own = makeTranslator(lang);
    const [fact] = backgroundFacts(["Skipped 3 records"], [detail({ kind: "deletedRecordsSkipped", count: 3 })], own);
    expect(fact).toContain((3).toLocaleString(lang));
    expect(fact).not.toMatch(/[{}|]/);
  });

  it("leaves out the engine's document scope disclaimer", () => {
    expect(backgroundFacts(["Bounded semantic PDF inspection; …"], [detail({ kind: "documentScope" })], t)).toEqual([]);
  });

  it("returns only notes that have no structured detail", () => {
    expect(unexplainedNotes(["a", "b"], [detail({ kind: "jsonWrapper", key: "k" })])).toEqual(["b"]);
    expect(unexplainedNotes()).toEqual([]);
  });
});

describe("doneMessages", () => {
  it("reports only findings the preview did not already show", () => {
    const known = diagnostic();
    const fresh = diagnostic({ construct: "comment", message: "Comments were omitted." });
    const docx = { sections: 1, paragraphs: 1, runs: 1, headings: 0, tables: 0, images: 0, hyperlinks: 0, headerParagraphs: 0, footerParagraphs: 0, characters: 1, textPreview: "", diagnostics: [known] };
    const outcome: ConvertOutcome = {
      rows: 0,
      inputBytes: 1,
      outputBytes: 1,
      outputPath: "out.md",
      durationMs: 1,
      document: { pages: null, fallbackPages: 0, fidelity: "markdown-semantic-editable", diagnostics: [known, fresh] },
      noteDetails: [detail({ kind: "emptyObjects", columns: ["meta"] })],
    };
    const messages = doneMessages(info({ format: "docx", family: "document", document: docx }), outcome, "markdown", t);
    expect(ids(messages)).toEqual(["empty-objects", "diagnostic-omitted"]);
    expect(messages[1].details).toEqual(["comment: Comments were omitted."]);
  });
});

describe("doneMessages for columns", () => {
  it("leaves out a column the preview already flagged", () => {
    const outcome: ConvertOutcome = {
      rows: 10,
      inputBytes: 1,
      outputBytes: 1,
      outputPath: "out.parquet",
      durationMs: 1,
      document: null,
      noteDetails: [detail({ kind: "typeRecovery", columns: ["zip", "id"], count: 900 })],
    };
    const seen = info({ noteDetails: [detail({ kind: "typeRecovery", columns: ["zip"], count: 900 })] });
    const [found] = doneMessages(seen, outcome, "parquet", t);
    expect(found.details).toEqual(["id"]);
    const all = info({ noteDetails: [detail({ kind: "typeRecovery", columns: ["zip", "id"], count: 900 })] });
    expect(doneMessages(all, outcome, "parquet", t)).toEqual([]);
  });
});

describe("doneMessages for PDF to Word", () => {
  it("adds nothing for the page reflow the rail already explained", () => {
    const geometry = diagnostic({ code: "fidelity-loss", construct: "PDF fixed-page geometry", action: "flattened", message: "Reflowed." });
    const outcome: ConvertOutcome = {
      rows: 0,
      inputBytes: 1,
      outputBytes: 1,
      outputPath: "out.docx",
      durationMs: 1,
      document: { pages: 3, fallbackPages: 0, fidelity: "reflowed-editable", diagnostics: [geometry] },
    };
    expect(doneMessages(info({ format: "pdf", family: "document", pdf: pdf(0) }), outcome, "docx", t)).toEqual([]);
  });
});

describe("batch rows", () => {
  it("names a suggested separator once and groups diagnostics", () => {
    const messages = batchRowMessages(
      [detail({ kind: "suggestedDelimiter", key: ";" }), detail({ kind: "suggestedDelimiter", key: ";" })],
      [diagnostic()],
      t,
      "C:/data/prices.csv",
    );
    expect(messages.map((message) => message.title)).toEqual(["Read with semicolons as the separator", "1 item left out"]);
    expect(messages[0]?.body).toBe("To go back to commas, change the separator in Inspect.");
  });

  it("names a .tsv row's tab as the separator that restores its split", () => {
    const [message] = batchRowMessages([detail({ kind: "suggestedDelimiter", key: "," })], [], t, "rows.TSV");
    expect(message?.body).toBe("To go back to tabs, change the separator in Inspect.");
  });

  it("keeps notes without a detail", () => {
    expect(backgroundFacts(["plain"], [], t)).toEqual(["plain"]);
  });

  it("maps frame and transparency notes to translated messages", () => {
    const messages = batchRowMessages([detail({ kind: "frameChosen", count: 3 }), detail({ kind: "transparencyFlattened" })], [], t);
    expect(messages.map((message) => message.title)).toEqual(["Only the first of 3 frames was converted", "Transparency was written as white"]);
  });

  it("says the frames that were left out in the past, because the run is over", () => {
    const [message] = batchRowMessages([detail({ kind: "frameChosen", count: 3 })], [], t);
    expect(message).toEqual({ id: "frames", title: "Only the first of 3 frames was converted", tone: "loss" });
  });

  it("says that only the first slide or font was converted in the past too", () => {
    const titles = (["slideChosen", "fontMemberChosen"] as const).map((kind) => batchRowMessages([detail({ kind })], [], t)[0].title);
    expect(titles).toEqual(["Only the first slide was converted", "Only the first font was converted"]);
  });

  it("translates the dropped colour profile note and hides the raw text", () => {
    const note = "Colour profile dropped; colours may shift.";
    const details = [detail({ kind: "colorProfileDropped" })];
    const [message] = batchRowMessages(details, [], t);
    expect(message?.title).toBe("Colour profile dropped");
    expect(message?.body).toBe("Colours may shift.");
    expect(backgroundFacts([note], details, t)).toEqual([]);
    expect(unexplainedNotes([note], details)).toEqual([]);
    const done: ConvertOutcome = { rows: 0, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "out.gif", noteDetails: details };
    expect(ids(doneMessages(info(), done, "gif", t))).toEqual(["color-profile-dropped"]);
  });
});

const ENGINE_KINDS = [...ipcSource.match(/export type NoteKind = ([^;]+);/)![1].matchAll(/"(\w+)"/g)].map((match) => match[1] as NoteKind);

describe.each(LANGS.map((language) => language.code))("raw notes in %s", (lang) => {
  const tr = makeTranslator(lang);
  const input = "C:/Users/x/frames/animated.gif";
  const cliNote = `'${input}' holds 3 frames; converted the first. Another frame can be chosen by number (--page N for one of them or --page all for every frame on the command line).`;

  it.each(ENGINE_KINDS)("hides %s without CLI advice or the input path", (kind) => {
    const shown = [
      ...backgroundFacts([cliNote], [detail({ kind, key: "k", columns: ["c"], count: 3 })], tr),
      ...batchRowMessages([detail({ kind, key: ";", columns: ["c"], count: 3 })], [], tr).flatMap((message) => [message.title, message.body ?? ""]),
    ].join(" ");
    expect(shown).not.toContain("--page");
    expect(shown).not.toContain(input);
  });

  it("does not promise a mark in a table that shows the first ten rows, on a result row or on the open file", () => {
    const found = detail({ kind: "typeRecovery", columns: ["zip"], count: 10000 });
    const said = tr("noticeReadAsTextRowBody", { rows: 10000 });
    expect(batchRowMessages([found], [], tr)[0].body).toBe(said);
    expect(foundMessages([found], tr)[0].body).toBe(said);
  });

  it("translates frame and transparency notes", () => {
    const titles = batchRowMessages([detail({ kind: "frameChosen", count: 3 }), detail({ kind: "transparencyFlattened" })], [], tr).map((message) => message.title);
    expect(titles).toEqual([tr("changedFrames", { count: 3 }), tr("changedTransparency")]);
  });
});

const NOTICE_KINDS: NoteKind[] = [
  "typeRecovery",
  "emptyObjects",
  "colorProfileDropped",
  "svgFeaturesIgnored",
  "svgRasterisedInPlace",
  "colorModeConverted",
  "rawPreviewOnly",
  "rawPreviewColourUntagged",
  "missingGlyphs",
  "pdfTablesDetected",
  "pdfTablesLowConfidence",
  "uncalculatedFormulas",
  "typeNormalized",
  "valueDetailLost",
  "serialDatesKept",
  "nonFiniteEmptied",
  "nonFiniteAsText",
  "integerPrecision",
  "decimalPrecision",
  "timestampPrecision",
  "timestampZoneDropped",
  "emptyStringsAsNull",
  "blankHeaderRenamed",
  "titleLineAsHeader",
  "numbersAsText",
  "emptyTableColumnsNotStored",
  "embeddedBinaryNotCarried",
  "calendarPartsDropped",
  "audioResampled",
  "audioChannelsDuplicated",
  "audioChannelsMixed",
  "audioBitDepthReduced",
  "audioTagsDropped",
  "audioGenerationLoss",
  "audioLossyEncode",
  "audioFramesSkipped",
  "audioEndMissing",
  "audioSpeakersMoved",
  "gifBytesSkipped",
  "jsonListsLeftOut",
  "jsonMembersLeftOut",
  "addonLoss",
  "addonNote",
  "archiveSpecialDropped",
  "archiveHardlinksCopied",
  "archiveTimesRounded",
  "archiveTimesClamped",
  "archiveModesDropped",
  "archiveOwnersDropped",
  "archiveXattrsDropped",
  "archiveWindowsNames",
  "archiveCaseCollisions",
  "archiveGzipMembers",
  "archiveIsoNames",
  "archiveDataAfterEnd",
  "archiveUdfNotRead",
  "captionConstructsDropped",
  "captionTimingKept",
  "captionTimesRounded",
  "captionTextAsMarkup",
  "contentLeftOut",
  "captionTextEmpty",
  "videoStreamsDropped",
  "videoChaptersDropped",
  "videoMetadataDropped",
  "videoBrandFound",
  "videoAudioCopied",
  "videoAudioReencoded",
  "fontBlocksDropped",
  "fontMemberChosen",
  "modelFeaturesDropped",
  "modelRepresentationChanged",
  "videoStreamDamage",
  "slideObjectsUnsupported",
  "slideContentNotDrawn",
  "slideFontsSubstituted",
  "hiddenSlidesIncluded",
  "slideChosen",
  "sheetChosen",
  "emptySheetsSkipped",
  "pdfGraphicsNotReproduced",
  "pdfSlidesPositioned",
  "labelsLeftOut",
  "cameraDataNotCarried",
  "geodataDropped",
  "comicEntriesIgnored",
];

const OTHER_KINDS: Record<string, NoteKind[]> = {
  jsonFact: ["jsonWrapper"],
  deletedFact: ["deletedRecordsSkipped"],
  predictedOrBatchOnly: ["multiFrame", "frameChosen", "transparencyFlattened", "nonTabular", "suggestedDelimiter", "detectedEncoding"],
  hidden: [
    "documentScope",
    "missingMarkersAsText",
    "declaredTypeFallback",
    "statisticalFileReport",
    "geodataReport",
    "sparseColumns",
  ],
};


describe("every engine note kind", () => {
  it("is rendered as a notice, handled elsewhere, or listed as hidden", () => {
    const listed = [...NOTICE_KINDS, ...Object.values(OTHER_KINDS).flat()];
    expect([...listed].sort()).toEqual([...ENGINE_KINDS].sort());
  });

  describe.each(LANGS.map((language) => language.code))("in %s", (lang) => {
    const tr = makeTranslator(lang);
    const note = "RAW ENGLISH SENTENCE";

    it.each(NOTICE_KINDS)("renders %s as a translated notice on every surface and hides the raw sentence", (kind) => {
      const details = [detail({ kind, columns: ["id"], count: 2, key: kind === "captionTimingKept" ? "zero-duration" : "voice-span" })];
      const done: ConvertOutcome = { rows: 1, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "out.xlsx", noteDetails: details };
      const english = doneMessages(info(), done, "xlsx", t);
      const shown = doneMessages(info(), done, "xlsx", tr);
      expect(shown).toHaveLength(1);
      expect(ids(batchRowMessages(details, [], tr))).toEqual(ids(shown));
      expect(ids(dataMessages(info({ noteDetails: details }), tr, () => {}))).toEqual(ids(shown));
      const text = [shown[0].title, shown[0].body ?? ""].join(" ");
      expect(text).not.toContain(note);
      expect(text).not.toMatch(/notice[A-Z]/);
      if (lang !== "en") expect(shown[0].title).not.toBe(english[0].title);
      expect(backgroundFacts([note], details, tr)).toEqual([]);
      expect(unexplainedNotes([note], details)).toEqual([]);
    });
  });

  it("names the rounded integers, their count and columns", () => {
    const details = [detail({ kind: "integerPrecision", columns: ["id", "n"], count: 3 })];
    const done: ConvertOutcome = { rows: 1, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "out.xlsx", noteDetails: details };
    const [message] = doneMessages(info(), done, "xlsx", t);
    expect(message.title).toBe("3 integers were rounded");
    expect(message.details).toEqual(["id", "n"]);
  });

  it("tells the user how many embedded vCard binaries were left out", () => {
    const details = [detail({ kind: "embeddedBinaryNotCarried", count: 3 })];
    const done: ConvertOutcome = { rows: 1, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "out.json", noteDetails: details };
    const [message] = doneMessages(info(), done, "json", t);
    expect(message.id).toBe("embedded-binary-not-carried");
    expect(message.title).toBe("3 embedded attachments were left out");
  });

  it("tells the user how many calendar parts were left out", () => {
    const details = [detail({ kind: "calendarPartsDropped", count: 1 }), detail({ kind: "calendarPartsDropped", count: 2 })];
    const done: ConvertOutcome = { rows: 1, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "out.json", noteDetails: details };
    const messages = doneMessages(info(), done, "json", t);
    expect(messages.map((message) => [message.id, message.title])).toEqual([["calendar-parts-dropped", "3 calendar parts were left out"]]);
  });

  it("tells the user that non-finite floats became empty cells, counting cells", () => {
    const details = [detail({ kind: "nonFiniteEmptied", columns: ["f"], count: 3 })];
    const done: ConvertOutcome = { rows: 1, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "out.xlsx", noteDetails: details };
    const [message] = doneMessages(info(), done, "xlsx", t);
    expect(message.id).toBe("non-finite-emptied");
    expect(message.title).toBe("3 NaN or infinite values left empty");
    expect(message.body).toBe("An XLSX number can’t hold them, so they read back as null.");
    expect(message.details).toEqual(["f"]);
  });

  it("tells the user that non-finite floats were written as text, counting cells", () => {
    const details = [detail({ kind: "nonFiniteAsText", columns: ["f"], count: 3 })];
    const done: ConvertOutcome = { rows: 1, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "out.json", noteDetails: details };
    const [message] = doneMessages(info(), done, "json", t);
    expect(message.id).toBe("non-finite-as-text");
    expect(message.title).toBe("3 NaN or infinite values written as text");
    expect(message.details).toEqual(["f"]);
  });

  it("tells the user that a table without rows lost its column names, counting columns", () => {
    const details = [detail({ kind: "emptyTableColumnsNotStored", columns: ["a", "b"], count: null })];
    const done: ConvertOutcome = { rows: 0, inputBytes: 1, outputBytes: 3, durationMs: 1, outputPath: "out.json", noteDetails: details };
    const [message] = doneMessages(info(), done, "json", t);
    expect(message.id).toBe("empty-table-columns-not-stored");
    expect(message.title).toBe("2 column names were not stored");
    expect(message.details).toEqual(["a", "b"]);
  });

  it("keeps the changed-type notice for close types", () => {
    const details = [detail({ kind: "typeNormalized", columns: ["a", "b"], count: null })];
    const done: ConvertOutcome = { rows: 1, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "out.xlsx", noteDetails: details };
    const [message] = doneMessages(info(), done, "xlsx", t);
    expect(message.id).toBe("type-normalized");
    expect(message.title).toBe("2 columns changed type");
    expect(message.body).toBe("The output has no matching type, so a close one was used.");
  });

  it("tells lost detail apart from a changed type", () => {
    const details = [
      detail({ kind: "typeNormalized", columns: ["a"], count: null }),
      detail({ kind: "valueDetailLost", columns: ["a", "b"], count: null }),
    ];
    const messages = foundMessages(details, t);
    expect(ids(messages)).toEqual(["type-normalized", "value-detail-lost"]);
    expect(messages[1].title).toBe("Detail lost in 2 columns");
    expect(messages[1].details).toEqual(["a", "b"]);
  });

  describe.each(LANGS.map((language) => language.code))("serial dates kept in %s", (lang) => {
    const tr = makeTranslator(lang);
    const date = detail({ kind: "serialDatesKept", columns: ["when"], count: 3 });

    it("renders its own title and body, not the close-type copy", () => {
      const [message] = foundMessages([date], tr);
      expect(message.id).toBe("serial-dates-kept");
      expect(message.title).toContain("3");
      expect(message.title).not.toBe(tr("noticeTypeNormalizedTitle", { count: 1 }));
      expect(message.body).not.toBe(tr("noticeTypeNormalizedBody"));
      expect(message.details).toEqual(["when"]);
    });

    it("sits beside the formula notice when both apply", () => {
      const formulas = detail({ kind: "uncalculatedFormulas", columns: ["calc"], count: 4 });
      expect(ids(foundMessages([formulas, date], tr))).toEqual(["uncalculated-formulas", "serial-dates-kept"]);
    });
  });

  it("says in English how many dates were kept as serial numbers and why", () => {
    const [message] = foundMessages([detail({ kind: "serialDatesKept", columns: ["when"], count: 2 })], t);
    expect(message.title).toBe("2 dates kept as serial numbers");
    expect(message.body).toBe("They fall outside Excel’s date range, so the column reads as text.");
    expect(message.details).toEqual(["when"]);
  });

  it("isolates counts in Arabic", () => {
    const tr = makeTranslator("ar");
    const details = [detail({ kind: "timestampPrecision", columns: ["ts"], count: 12 })];
    const done: ConvertOutcome = { rows: 1, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "out.xlsx", noteDetails: details };
    expect(doneMessages(info(), done, "xlsx", tr)[0].title).toContain("\u206812\u2069");
  });
});

describe("the decimal precision notice", () => {
  const WORDS: Record<string, RegExp> = { en: /decimal/, es: /decimal/, fr: /décima/, ar: /عشري/ };

  for (const lang of Object.keys(WORDS)) {
    for (const count of [1, 5]) {
      it(`names decimals, not integers, in ${lang} for a count of ${count}`, () => {
        const tr = makeTranslator(lang as Lang);
        const [message] = foundMessages([detail({ kind: "decimalPrecision", columns: ["amount"], count })], tr);
        const [integer] = foundMessages([detail({ kind: "integerPrecision", columns: ["amount"], count })], tr);
        expect(message.id).toBe("decimal-precision");
        expect(message.title).toMatch(WORDS[lang]);
        expect(message.title).not.toBe(integer.title);
        expect(message.body).toBe(tr("noticeDecimalPrecisionBody"));
        expect(message.body).not.toBe(integer.body);
        expect(message.details).toEqual(["amount"]);
      });
    }
  }

  it("never says integer in English", () => {
    for (const count of [1, 3]) {
      const [message] = foundMessages([detail({ kind: "decimalPrecision", columns: ["a"], count })], t);
      expect(message.title.toLowerCase()).not.toContain("integer");
    }
  });

  it("names the tag fields an audio output could not store", () => {
    const details = [detail({ kind: "audioTagsDropped", columns: ["title", "cover art"], count: 2 })];
    const done: ConvertOutcome = { rows: 0, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "out.wav", noteDetails: details };
    const [message] = doneMessages(info(), done, "wav", t);
    expect(message.id).toBe("audio-tags-dropped");
    expect(message.title).toBe("2 tag fields left out");
    expect(message.body).toBe("The output format can’t store them.");
    expect(message.details).toEqual(["Title", "Cover picture"]);
    expect(doneMessages(info(), done, "wav", makeTranslator("fr"))[0].details).toEqual(["Titre", "Image de couverture"]);
  });

  it("says in English what changed for each audio loss", () => {
    const kinds: [NoteKind, string][] = [
      ["audioResampled", "Sample rate changed"],
      ["audioChannelsDuplicated", "Channels duplicated"],
      ["audioChannelsMixed", "Channels mixed down"],
      ["audioBitDepthReduced", "Bit depth reduced"],
      ["audioGenerationLoss", "Quality lost a second time"],
      ["audioLossyEncode", "The output is lossy"],
      ["audioEndMissing", "The end of the audio is missing"],
      ["audioSpeakersMoved", "Speaker positions not kept"],
    ];
    for (const [kind, title] of kinds) {
      expect(foundMessages([detail({ kind })], t).map((message) => message.title)).toEqual([title]);
    }
  });

  it("counts the damaged audio frames in English", () => {
    const title = (count: number) => foundMessages([detail({ kind: "audioFramesSkipped", count })], t)[0].title;
    expect(title(1)).toBe("1 damaged frame was skipped");
    expect(title(7)).toBe("7 damaged frames were skipped");
  });

  it("counts the JSON lists that were left out in English", () => {
    const title = (count: number) => foundMessages([detail({ kind: "jsonListsLeftOut", count })], t)[0].title;
    expect(title(1)).toBe("1 other list was left out");
    expect(title(2)).toBe("2 other lists were left out");
  });

  it("counts the JSON values beside the list that were left out in English", () => {
    const title = (count: number) => foundMessages([detail({ kind: "jsonMembersLeftOut", count })], t)[0].title;
    expect(title(1)).toBe("1 other value was left out");
    expect(title(3)).toBe("3 other values were left out");
  });

  it("names the empty sheets that were left out in English", () => {
    const message = (columns: string[]) => foundMessages([detail({ kind: "emptySheetsSkipped", columns })], t)[0];
    expect(message(["Notes"]).title).toBe("1 empty sheet was left out");
    expect(message(["Notes", "Spare"])).toMatchObject({ title: "2 empty sheets were left out", details: ["Notes", "Spare"], detailsAreNames: true });
  });

  it("counts the sheets and tables that were not converted in English", () => {
    const title = (count: number) => foundMessages([detail({ kind: "sheetChosen", count })], t)[0].title;
    expect(title(1)).toBe("1 sheet or table was not converted");
    expect(title(4)).toBe("4 sheets or tables were not converted");
  });

  it("counts the skipped GIF bytes in English", () => {
    const title = (count: number) => foundMessages([detail({ kind: "gifBytesSkipped", count })], t)[0].title;
    expect(title(1)).toBe("1 stray GIF byte was skipped");
    expect(title(15)).toBe("15 stray GIF bytes were skipped");
  });

  it("says in English what each archive note means, with its count", () => {
    const titles: [NoteKind, string][] = [
      ["archiveSpecialDropped", "3 special files left out"],
      ["archiveHardlinksCopied", "3 hard links stored as copies"],
      ["archiveTimesRounded", "3 modification times rounded"],
      ["archiveTimesClamped", "3 modification times moved into range"],
      ["archiveModesDropped", "Permissions left out for 3 entries"],
      ["archiveOwnersDropped", "Owner and group left out for 3 entries"],
      ["archiveXattrsDropped", "Extended attributes left out of 3 entries"],
      ["archiveWindowsNames", "3 names Windows can’t create"],
      ["archiveCaseCollisions", "3 names differ only in letter case"],
      ["archiveGzipMembers", "3 gzip members read as one file"],
    ];
    for (const [kind, title] of titles) {
      const [message] = foundMessages([detail({ kind, count: 3 })], t);
      expect(message.title).toBe(title);
      expect(message.body).toBeTruthy();
    }
  });

  it("says the disc image name set in English", () => {
    expect(foundMessages([detail({ kind: "archiveIsoNames", count: 1 })], t)[0].title).toBe("Names read from the disc image");
  });

  it("says that a TAR file holds more data after its end marker", () => {
    expect(foundMessages([detail({ kind: "archiveDataAfterEnd", count: 1 })], t)[0]).toMatchObject({
      title: "Data after the end of the archive left out",
      body: "The file goes on after the archive’s end marker. It may hold a second archive.",
    });
  });

  it("says that a disc image also holds files it did not read", () => {
    expect(foundMessages([detail({ kind: "archiveUdfNotRead", count: 1 })], t)[0]).toMatchObject({
      title: "The disc image also holds a UDF file system",
      body: "Only its ISO 9660 files were read. The UDF side may hold others.",
    });
  });

  it("uses the singular for one archive entry and sums counts of the same kind", () => {
    expect(foundMessages([detail({ kind: "archiveSpecialDropped", count: 1 })], t)[0].title).toBe("1 special file left out");
    const twice = [detail({ kind: "archiveModesDropped", count: 2 }), detail({ kind: "archiveModesDropped", count: 5 })];
    expect(foundMessages(twice, t)).toHaveLength(1);
    expect(foundMessages(twice, t)[0].title).toBe("Permissions left out for 7 entries");
  });

  it("isolates the archive count in Arabic", () => {
    expect(foundMessages([detail({ kind: "archiveWindowsNames", count: 4 })], makeTranslator("ar"))[0].title).toContain("\u20684\u2069");
  });

  it("isolates the audio tag count in Arabic", () => {
    const details = [detail({ kind: "audioTagsDropped", columns: ["a", "b", "c"], count: 3 })];
    expect(foundMessages(details, makeTranslator("ar"))[0].title).toContain("\u20683\u2069");
  });
});
