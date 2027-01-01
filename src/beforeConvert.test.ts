import { describe, expect, it, vi } from "vitest";
import { beforeConvert, outcomeChanges, whatChanged } from "./beforeConvert";
import { LANGS, makeTranslator } from "./i18n";
import {
  LOSS_NOTE_KINDS,
  type BatchFileOutcome,
  type ConvertOutcome,
  type DesktopInspection,
  type Diagnostic,
  type DiagnosticReason,
  type DocumentConversionReport,
  type NoteDetail,
  type NoteKind,
} from "./ipc.generated";
import { XLSX_MAX_DATA_ROWS } from "./messages";
import { inspection, picture } from "./testing/inspection";
import { deck, mesh, sound } from "./testing/stageFixtures";
import { REFUSED_PLAN, REMUX_PLAN } from "./tests/video-streams/fixtures";

const t = makeTranslator("en");

function diagnostic(over: Partial<Diagnostic> = {}, reason?: DiagnosticReason): Diagnostic {
  return {
    code: "unsupported-content",
    severity: "warning",
    location: { packagePart: null, page: null, slide: null, object: null },
    construct: "picture",
    action: "omitted",
    fidelityImpact: "partial-content",
    message: "It was left out.",
    reason,
    ...over,
  };
}

const page = (n: number) => diagnostic({ construct: "page", action: "rasterized", fidelityImpact: "non-editable-fallback", location: { packagePart: null, page: n, slide: null, object: null } });

const DRAWING = diagnostic({}, { id: "docx-drawing-omitted", params: {} });
const LAYOUT = diagnostic({ action: "flattened", code: "fidelity-loss" }, { id: "pdf-fixed-page-geometry-reflowed", params: {} });

const pdf = (pages: number[], fallback = pages.length) =>
  inspection({
    format: "pdf",
    family: "document",
    pdf: { pages: 9, positionedText: 0, tables: 0, images: 0, imageFallbackPages: fallback, textPreview: "", diagnostics: pages.map(page) },
  });

const markdown = (...diagnostics: Diagnostic[]) =>
  inspection({
    format: "markdown",
    family: "document",
    document: {
      sections: 1,
      paragraphs: 1,
      runs: 1,
      headings: 0,
      tables: 0,
      images: 0,
      hyperlinks: 0,
      headerParagraphs: 0,
      footerParagraphs: 0,
      characters: 1,
      textPreview: "",
      diagnostics,
    },
  });

const outcome: ConvertOutcome = { rows: 0, inputBytes: 1, outputBytes: 1, outputPath: "out.docx", durationMs: 1 };
const noted = (kind: NoteKind, over: Partial<NoteDetail> = {}): NoteDetail => ({ kind, key: null, columns: [], count: 1, ...over });
const report = (fidelity: DocumentConversionReport["fidelity"], ...diagnostics: Diagnostic[]): DocumentConversionReport => ({
  pages: null,
  fallbackPages: diagnostics.filter((each) => each.construct === "page").length,
  fidelity,
  diagnostics,
});

const list = (info: DesktopInspection, target: string, over: Partial<Parameters<typeof beforeConvert>[0]> = {}) =>
  beforeConvert({ info, target, allFrames: false, ...over }, t);

const slides = (over: Parameters<typeof deck>[0] = {}) => inspection({ format: "pptx", family: "presentation", presentation: deck(over) });
const tagged = (fields: string[], coverBytes?: number) =>
  inspection({ format: "mp3", family: "audio", audio: sound({ tags: fields.map((field) => ({ field, value: "x" })), tagCount: fields.length, coverBytes }) });
const model = () => inspection({ format: "obj", family: "model", model: mesh() });

const one = (info: DesktopInspection, target: string, id: string, over: Partial<Parameters<typeof beforeConvert>[0]> = {}) => {
  const found = list(info, target, over).find((notice) => notice.id === id);
  expect(found, id).toBeDefined();
  return found!;
};

describe("beforeConvert mapping", () => {
  it("names the one scanned page and where it is", () => {
    expect(one(pdf([4]), "docx", "pdf-scanned")).toMatchObject({
      title: "Page 4 stays a picture",
      body: "Scanned: its text can’t be edited or searched.",
      tone: "loss",
      place: { kind: "page", id: 4 },
    });
    expect(one(pdf([4]), "docx", "pdf-scanned").details).toBeUndefined();
  });

  it("counts the scanned pages when only one of several is located", () => {
    const notice = one(pdf([4], 2), "docx", "pdf-scanned");
    expect(notice.title).toBe("2 pages stay pictures");
    expect(notice.place).toBeUndefined();
    expect(notice.details).toBeUndefined();
  });

  it("counts an untitled left-out diagnostic as a loss whatever its impact", () => {
    expect(one(markdown(diagnostic({ fidelityImpact: "minor" })), "pdf", "diagnostic-omitted").tone).toBe("loss");
  });

  it("counts several scanned pages and lists them", () => {
    const notice = one(pdf([2, 5, 6]), "docx", "pdf-scanned");
    expect(notice.title).toBe("3 pages stay pictures");
    expect(notice.body).toBe("Scanned: their text can’t be edited or searched.");
    expect(notice.tone).toBe("loss");
    expect(notice.place).toBeUndefined();
    expect(notice.details).toHaveLength(3);
    expect(list(pdf([2, 5, 6]), "docx").some((each) => each.id === "diagnostic-rasterized")).toBe(false);
  });

  it("says a PDF going to Word is rebuilt, as a note", () => {
    expect(one(pdf([], 0), "docx", "pdf-reflow")).toMatchObject({ title: "Word output is editable, not identical", tone: "note" });
  });

  it("counts the pictures a Markdown file leaves out as a loss", () => {
    const reason = { id: "markdown-image-not-imported", params: { count: 3 } };
    const notice = one(markdown(diagnostic({}, reason)), "docx", "reason-markdown-image-not-imported");
    expect(notice).toMatchObject({ title: "3 pictures left out", tone: "loss" });
    expect(notice.body).toBeTruthy();
  });

  it.each([
    ["markdown-metadata-block-omitted", "Front matter left out"],
    ["markdown-table-alignment-dropped", "Table alignment left out"],
    ["markdown-code-block-normalized", "Code becomes one paragraph"],
  ])("titles %s as a note", (id, title) => {
    expect(one(markdown(diagnostic({}, { id, params: {} })), "docx", `reason-${id}`)).toMatchObject({ title, tone: "note" });
  });

  it("groups repeats of one reason under one title and keeps every sentence", () => {
    const reason = { id: "docx-drawing-omitted", params: {} };
    const notice = one(markdown(diagnostic({}, reason), diagnostic({}, reason), page(7)), "pdf", "reason-docx-drawing-omitted");
    expect(notice.title).toBe("Drawings left out");
    expect(notice.body).toContain("drawing");
    expect(notice.details).toBeUndefined();
    const paged = { ...page(7), action: "omitted" as const, reason };
    expect(one(markdown(diagnostic({}, reason), paged), "pdf", "reason-docx-drawing-omitted").details).toEqual([expect.stringContaining("Page 7")]);
  });

  it.each([
    ["docx-list-flattened", "List numbers and bullets left out"],
    ["docx-table-flattened", "Merged cells split"],
  ])("counts a flattened %s with partial content as a loss", (id, title) => {
    const flattened = diagnostic({ action: "flattened" }, { id, params: {} });
    expect(one(markdown(flattened), "pdf", `reason-${id}`)).toMatchObject({ title, tone: "loss" });
    const minor = diagnostic({ action: "flattened", fidelityImpact: "minor" }, { id, params: {} });
    expect(one(markdown(minor), "pdf", `reason-${id}`).tone).toBe("note");
  });

  it.each(["flattened", "substituted", "normalized"] as const)("counts an untitled %s diagnostic by what it loses", (action) => {
    expect(one(markdown(diagnostic({ action })), "pdf", `diagnostic-${action}`).tone).toBe("loss");
    expect(one(markdown(diagnostic({ action, fidelityImpact: "minor" })), "pdf", `diagnostic-${action}`).tone).toBe("note");
  });

  it("merges the variants of one reason that share a title into one notice", () => {
    const info = markdown(
      diagnostic({}, { id: "text-control-removed-at-line", params: { line: 3 } }),
      diagnostic({}, { id: "text-control-removed-on-page", params: { page: 2 } }),
    );
    expect(list(info, "pdf").filter((notice) => notice.title === "Control characters removed")).toHaveLength(1);
  });

  it("falls back to the action group for a reason without a title", () => {
    const info = markdown(diagnostic({}, { id: "not-a-known-reason", params: {} }), diagnostic());
    expect(one(info, "pdf", "diagnostic-omitted")).toMatchObject({ tone: "loss", details: [expect.any(String), expect.any(String)] });
  });

  it("warns that plain text drops formatting", () => {
    expect(one(markdown(), "plain-text", "plain-text")).toMatchObject({ title: "Formatting becomes plain text", tone: "loss" });
  });

  it("notes that any transparent area becomes white in a JPG", () => {
    const info = inspection({ format: "png", family: "image", image: { ...picture!, colorType: "RGBA8" } });
    expect(one(info, "jpg", "transparency")).toMatchObject({ title: "Any transparent area becomes white", tone: "note" });
  });

  it("warns that only the first frame converts until every frame is chosen", () => {
    const info = inspection({ format: "gif", family: "image", image: { ...picture!, frames: 4 } });
    expect(one(info, "png", "frames")).toMatchObject({ title: "This image has 4 frames", tone: "loss" });
    expect(list(info, "png", { allFrames: true }).some((notice) => notice.id === "frames")).toBe(false);
  });

  it("warns about the Excel row limit", () => {
    expect(one(inspection({ rowCount: XLSX_MAX_DATA_ROWS + 1 }), "xlsx", "excel-rows")).toMatchObject({ title: "Too many rows for Excel", tone: "loss" });
  });

  it("says why CSV is proposed for a file with more rows than Excel holds, unless CSV was remembered", () => {
    const long = inspection({ format: "parquet", rowCount: XLSX_MAX_DATA_ROWS + 1 });
    expect(one(long, "csv", "excel-rows-csv")).toMatchObject({ title: "Too many rows for Excel", tone: "note" });
    const ids = (info: typeof long, target: string, over = {}) => list(info, target, over).map((notice) => notice.id);
    expect(ids(long, "csv", { remembered: "csv" })).not.toContain("excel-rows-csv");
    expect(ids(long, "json")).not.toContain("excel-rows-csv");
    expect(ids({ ...long, rowCount: XLSX_MAX_DATA_ROWS }, "csv")).not.toContain("excel-rows-csv");
  });

  it("puts a blocking notice first as a loss", () => {
    const blocking = [{ id: "audio-same-format", title: "This file is already WAV" }];
    expect(list(pdf([4]), "docx", { blocking })[0]).toMatchObject({ id: "audio-same-format", tone: "loss" });
  });

  it("keeps the separator notice and its action as a note", () => {
    const readWith = vi.fn();
    const [notice] = beforeConvert({ info: inspection({ suggestedDelimiter: ";" }), target: "parquet", allFrames: false }, t, { readWith, gotIt: () => {} });
    expect(notice).toMatchObject({ id: "separator", tone: "note" });
    notice.action?.run();
    expect(readWith).toHaveBeenCalledWith(",");
  });

  it("says which file is replaced", () => {
    expect(one(inspection(), "parquet", "replaces", { replaces: "orders.parquet" })).toMatchObject({
      title: "Replaces orders.parquet",
      body: "The older orders.parquet is replaced when the new file is complete",
      tone: "note",
    });
  });

  it("carries the video plan as a note and a refusal as a loss", () => {
    expect(one(inspection({ format: "mkv", family: "video" }), "mp4", "video-plan", { plan: REMUX_PLAN }).tone).toBe("note");
    expect(one(inspection({ format: "mkv", family: "video" }), "webm", "video-plan", { plan: REFUSED_PLAN })).toMatchObject({
      tone: "loss",
      body: "The chosen format can’t hold this file’s video or sound as it is, and Iqleb doesn’t re-encode it. Choose another format.",
    });
  });

  it.each([
    ["a PDF going to a table", pdf([], 0), "pdf>xlsx", "Beta route: check every sheet", "Tables are found from the layout of each page."],
    ["a deck", inspection({ format: "pptx", family: "presentation" }), "pptx>png", "Beta route: check the pictures", t("betaBody")],
    ["a model", inspection({ format: "stl", family: "model" }), "stl>obj", "Beta route: open the result in your 3D app", "Its OBJ files haven’t been checked in other 3D apps yet."],
    ["any other route", inspection(), "csv>parquet", "Beta route: check the result", t("betaBody")],
  ])("words the beta note for %s and lets it be dismissed once", (_name, info, route, title, body) => {
    const gotIt = vi.fn();
    const notice = beforeConvert({ info, target: route.split(">")[1], allFrames: false, betaRoutes: [route] }, t, { readWith: () => {}, gotIt }).at(-1)!;
    expect(notice).toMatchObject({ id: `beta:${route}`, title, body, tone: "note", once: true });
    expect(notice.action?.label).toBe("Got it");
    notice.action?.run();
    expect(gotIt).toHaveBeenCalledWith(route);
  });

  it("names the route as the subject of the general beta sentence", () => {
    expect(t("betaBody")).toMatch(/^This route runs normally/);
  });

  it("orders losses first, then notes, then the beta note", () => {
    const tones = list(pdf([4]), "docx", { betaRoutes: ["pdf>docx"], replaces: "a.docx" }).map((notice) => [notice.tone, notice.once ?? false]);
    expect(tones).toEqual([
      ["loss", false],
      ["note", false],
      ["note", false],
      ["note", true],
    ]);
  });

  it("names what is replaced before the other notes, because a narrow bar shows only the first", () => {
    const info = inspection({ suggestedDelimiter: ";" });
    expect(list(info, "parquet", { replaces: "orders.parquet" }).map(({ id }) => id)).toEqual(["replaces", "separator"]);
    expect(list(info, "parquet", { mayReplace: true }).map(({ id }) => id)).toEqual(["replaces", "separator"]);
  });

  it("has nothing to say for a plain route", () => {
    expect(list(inspection(), "parquet")).toEqual([]);
  });
});

describe("what a deck, a sound file and a model lose, before converting", () => {
  const CHARTS = { unsupported: [{ kind: "chart", count: 2, slides: [1, 2] }, { kind: "animation", count: 1, slides: [3] }] };

  it.each([
    ["pdf", {}, false, "4 slides get grey boxes"],
    ["png", {}, true, "4 slides get grey boxes"],
    ["png", {}, false, undefined],
    ["jpg", CHARTS, true, "2 slides get grey boxes"],
    ["jpg", CHARTS, false, "1 slide gets a grey box"],
    ["pdf", { unsupported: [CHARTS.unsupported[1]] }, false, undefined],
    ["plain-text", {}, false, undefined],
  ])("counts the slides with a grey box that a deck writes to %s: %o, every slide %s", (target, over, allFrames, title) => {
    const said = list(slides(over), target, { allFrames }).find(({ id }) => id === "slide-objects-unsupported");
    expect(said?.title).toBe(title);
    if (said) expect(said).toMatchObject({ body: t("noticeSlideObjectsBody"), tone: "loss" });
  });

  it.each(LANGS.map(({ code }) => code))("names the tag fields the target cannot hold in %s, in the words of the Tags list", (lang) => {
    const tr = makeTranslator(lang);
    const said = beforeConvert({ info: tagged(["title", "album", "mood"], 4_000), target: "aiff", allFrames: false }, tr).find(({ id }) => id === "audio-tags-dropped");
    expect(said).toEqual({
      id: "audio-tags-dropped",
      title: tr("noticeAudioTagsDroppedTitle", { count: 3 }),
      body: tr("noticeAudioTagsDroppedBody"),
      details: [tr("tagAlbum"), "mood", tr("tagCover")],
      detailsAreNames: true,
      tone: "loss",
    });
  });

  it("says nothing of tags that the target keeps", () => {
    expect(list(tagged(["title", "album"], 4_000), "flac")).toEqual([]);
  });

  it("names the parts of a model that the target has no place for", () => {
    expect(one(model(), "stl", "model-features-dropped")).toMatchObject({
      title: "Part of the model is left out",
      body: t("noticeModelFeaturesDroppedBody"),
      details: ["Vertex normals", "Groups", "Materials"],
      detailsAreNames: true,
      tone: "loss",
    });
    expect(list(model(), "obj")).toEqual([]);
  });

  it.each([
    ["slideObjectsUnsupported", slides(), "pdf"],
    ["audioTagsDropped", tagged(["album"]), "aiff"],
    ["modelFeaturesDropped", model(), "stl"],
  ] as const)("leaves %s to the report of the engine once the file is written", (kind, info, target) => {
    expect(list(info, target)).toHaveLength(1);
    expect(whatChanged({ info, target, allFrames: false }, outcome, t)).toEqual([]);
    const written = { ...outcome, noteDetails: [noted(kind, { columns: ["album"] })] };
    expect(whatChanged({ info, target, allFrames: false }, written, t)).toHaveLength(1);
  });
});

describe("whatChanged", () => {
  it("repeats only the losses, in the past tense", () => {
    const changed = whatChanged({ info: pdf([4]), target: "docx", allFrames: false }, outcome, t);
    expect(changed).toEqual([
      expect.objectContaining({ title: "Page 4 was written as a picture", body: "Scanned: its text can’t be edited or searched.", tone: "loss" }),
    ]);
  });

  it.each([
    ["plain text", markdown(), "plain-text", "Formatting was written as plain text"],
    ["frames", inspection({ format: "gif", family: "image", image: { ...picture!, frames: 4 } }), "png", "Only the first of 4 frames was converted"],
  ])("says %s in the past tense", (_name, info, target, title) => {
    const changed = whatChanged({ info, target, allFrames: false }, outcome, t);
    expect(changed.map((notice) => notice.title)).toEqual([title]);
    expect(changed[0].body ?? "").not.toMatch(/unless you tick/);
  });

  it("leaves out the Excel row preview once the file is written", () => {
    expect(whatChanged({ info: inspection({ rowCount: XLSX_MAX_DATA_ROWS + 1 }), target: "xlsx", allFrames: false }, outcome, t)).toEqual([]);
  });

  it("adds what the conversion found", () => {
    const found = { ...outcome, noteDetails: [{ kind: "audioResampled" as const, key: null, columns: [], count: null }] };
    const changed = whatChanged({ info: inspection(), target: "parquet", allFrames: false }, found, t);
    expect(changed).toEqual([expect.objectContaining({ id: "audio-resampled", tone: "loss" })]);
  });

  it("marks what the engine calls a loss as a loss and names it before the notes", () => {
    const noteDetails = [noted("typeRecovery", { columns: ["a"] }), noted("audioResampled")];
    const changed = whatChanged({ info: inspection(), target: "parquet", allFrames: false }, { ...outcome, noteDetails }, t);
    expect(changed.map((notice) => [notice.id, notice.tone])).toEqual([
      ["audio-resampled", "loss"],
      ["read-as-text", "note"],
    ]);
  });

  it("names what a document lost while converting by its reason", () => {
    const document = report("markdown-semantic-editable", DRAWING);
    const changed = whatChanged({ info: { ...markdown(), format: "docx" }, target: "markdown", allFrames: false }, { ...outcome, document }, t);
    expect(changed).toEqual([expect.objectContaining({ title: "Drawings left out", tone: "loss" })]);
  });

  it("counts a loss without a translated reason in words that also fit a finished file", () => {
    expect(one(markdown(diagnostic()), "pdf", "diagnostic-omitted").title).toBe("1 item left out");
    const document = report("markdown-semantic-editable", diagnostic());
    const changed = whatChanged({ info: markdown(), target: "html", allFrames: false }, { ...outcome, document }, t);
    expect(changed.map(({ title }) => title)).toEqual(["1 item left out"]);
  });

  it("says a loss again that reading had already found", () => {
    const noteDetails = [noted("timestampZoneDropped", { columns: ["at"] })];
    const changed = whatChanged({ info: inspection({ noteDetails }), target: "parquet", allFrames: false }, { ...outcome, noteDetails }, t);
    expect(changed).toEqual([expect.objectContaining({ id: "timestamp-zone-dropped", tone: "loss" })]);
  });
});

const file = (over: Partial<BatchFileOutcome>): BatchFileOutcome => ({ index: 0, input: "/d/a.csv", ok: true, outputPath: "/d/a.out", ...over });
const said = (messages: { title: string; body?: string; tone?: string }[]) => messages.map(({ title, body, tone }) => [title, body, tone]);

describe("a scanned page", () => {
  const beforeAndAfter = (pages: number[], target: string, tr = t) => {
    const input = { info: pdf(pages), target, allFrames: false };
    return [beforeConvert(input, tr), whatChanged(input, outcome, tr)].map((messages) => said(messages.filter(({ id }) => id === "pdf-scanned"))[0]);
  };

  it.each(["docx", "pptx"])("stays a picture in %s, before and after", (target) => {
    const one = "Scanned: its text can’t be edited or searched.";
    expect(beforeAndAfter([4], target)).toEqual([["Page 4 stays a picture", one, "loss"], ["Page 4 was written as a picture", one, "loss"]]);
    const several = "Scanned: their text can’t be edited or searched.";
    expect(beforeAndAfter([2, 5], target)).toEqual([["2 pages stay pictures", several, "loss"], ["2 pages were written as pictures", several, "loss"]]);
  });

  it.each(["markdown", "html", "epub", "plain-text", "csv", "xlsx", "parquet"])("is left out of %s, before and after", (target) => {
    const one = ["Page 4 left out", "Scanned: it has no text to read. Word keeps it as a picture.", "loss"];
    expect(beforeAndAfter([4], target)).toEqual([one, one]);
    const several = ["2 pages left out", "Scanned: they have no text to read. Word keeps them as pictures.", "loss"];
    expect(beforeAndAfter([2, 5], target)).toEqual([several, several]);
  });

  it.each(LANGS.map(({ code }) => code))("names Word in %s only as the format that would keep a page left out", (lang) => {
    for (const pages of [[4], [2, 5]]) {
      const body = (target: string) => beforeAndAfter(pages, target, makeTranslator(lang)).map(([, text]) => text);
      for (const text of [...body("docx"), ...body("pptx")]) expect(text).not.toContain("Word");
      for (const text of [...body("html"), ...body("xlsx")]) expect(text).toContain("Word");
    }
  });

  it("is said once when the report of the run names it too, alone and in a folder", () => {
    const reason = { id: "pdf-image-only-page-omitted", params: { count: 1, pages: "4" } };
    const omitted = diagnostic({ construct: "image-only PDF page", location: { packagePart: null, page: 4, slide: null, object: null } }, reason);
    const document = { ...report("markdown-semantic-editable", omitted), fallbackPages: 1 };
    const single = whatChanged({ info: pdf([4]), target: "markdown", allFrames: false }, { ...outcome, document }, t);
    expect(single.map(({ title }) => title)).toEqual(["Page 4 left out"]);
    expect(said(outcomeChanges(file({ document }), "markdown", t))).toEqual(said(single));
  });
});

describe("outcomeChanges", () => {
  it.each<[string, DesktopInspection, string, Partial<BatchFileOutcome>]>([
    ["a scanned PDF page", pdf([4]), "docx", { document: report("reflowed-editable", page(4), LAYOUT) }],
    ["a document written as plain text", markdown(), "plain-text", { document: report("plain-text-flattened", diagnostic({ action: "flattened" })) }],
    ["the frames left out", inspection({ format: "gif", family: "image", image: { ...picture!, frames: 4 } }), "png", { noteDetails: [noted("frameChosen", { count: 4 })] }],
    ["transparency in a JPG", inspection({ format: "png", family: "image", image: picture }), "jpg", { noteDetails: [noted("transparencyFlattened")] }],
    ["partial transparency in a GIF", inspection({ format: "png", family: "image", image: picture }), "gif", { noteDetails: [noted("transparencyFlattened")] }],
    ["a drawing left out of a document", markdown(DRAWING), "html", { document: report("html-semantic-readable", DRAWING) }],
    ["rounded numbers beside a renamed column", inspection(), "xlsx", { noteDetails: [noted("blankHeaderRenamed", { columns: ["a"] }), noted("integerPrecision", { columns: ["b"] })] }],
  ])("says %s as a finished single file does", (_name, info, target, over) => {
    const single = whatChanged({ info, target, allFrames: false }, { ...outcome, ...over } as ConvertOutcome, t);
    expect(single[0].tone).toBe("loss");
    expect(said(outcomeChanges(file(over), target, t))).toEqual(said(single));
  });

  it.each(LOSS_NOTE_KINDS)("says %s, which the engine calls a loss, as a loss", (kind) => {
    const changes = outcomeChanges(file({ noteDetails: [noted(kind, { key: "voice-span", columns: ["id"] })] }), "jpg", t);
    expect(said(changes)).toEqual([[expect.any(String), expect.any(String), "loss"]]);
  });

  it("says a scanned page that the output leaves out as left out, not as a picture", () => {
    const omitted = diagnostic({ construct: "page", location: { packagePart: null, page: 4, slide: null, object: null } }, { id: "pdf-image-only-page-omitted", params: {} });
    expect(outcomeChanges(file({ document: report("reflowed-editable", omitted) }), "markdown", t).map((change) => change.title)).toEqual(["Page 4 left out"]);
  });

  it("names each frame count once when several pictures became one PDF", () => {
    const noteDetails = [4, 12, 4].map((count) => noted("frameChosen", { count }));
    const changes = outcomeChanges(file({ noteDetails }), "pdf", t);
    expect(changes.map((change) => change.title)).toEqual(["Only the first of 4 frames was converted", "Only the first of 12 frames was converted"]);
    expect(new Set(changes.map((change) => change.id)).size).toBe(2);
  });

  it("adds how the text was read as notes, because nothing said it before converting", () => {
    const noteDetails = [noted("suggestedDelimiter", { key: ";" }), noted("detectedEncoding", { key: "Windows-1252" }), noted("nonTabular")];
    expect(outcomeChanges(file({ noteDetails }), "parquet", t).map((change) => [change.title, change.tone])).toEqual([
      ["Read as Windows-1252", "note"],
      ["Read with semicolons as the separator", "note"],
      ["This may not be a table", "note"],
    ]);
  });

  it("says from which row on a column was read as text, not that the row is marked in a preview a folder run has not", () => {
    const changes = outcomeChanges(file({ noteDetails: [noted("typeRecovery", { columns: ["zip"], count: 1000 })] }), "parquet", t);
    expect(said(changes)).toEqual([["1 column was read as text", "Some values after row 1,000 didn’t match.", "note"]]);
  });

  it("says nothing about a file that kept everything", () => {
    expect(outcomeChanges(file({}), "parquet", t)).toEqual([]);
    expect(outcomeChanges(file({ document: report("reflowed-editable", LAYOUT) }), "docx", t)).toEqual([]);
  });
});
