import {
  IMAGE_QUALITY_DEFAULT,
  ROW_GROUP_SIZE_DEFAULT,
  ZSTD_DEFAULT_LEVEL,
  FLAC_LEVEL_DEFAULT,
  audioControlsFor,
  carriesCameraData,
  clampRowGroupSize,
  clampZstdLevel,
  isAudioTarget,
  isCaptionFormat,
  isFixedWidthFormat,
  isImageTarget,
  printsTable,
  usesQuality,
} from "./formats";
import type { TKey, Translator } from "./i18n";
import { NO_TYPES } from "./components/table/readAs";
import type { ColumnTypeArg, DesktopInspection } from "./ipc.generated";
import { framesNeedOption, membersNeedOption, slidesNeedOption } from "./messages";
import {
  CAPTION_FORMATS,
  DEFAULT_PDF_OPTIONS,
  DIALECT_FORMATS,
  HTML_TABLES,
  type AudioControl,
  type AudioOptions,
  type Dialect,
  type ImageOptions,
  type PdfOptions,
} from "./state";
import { canSplit, type Split } from "./split";
import { streamsOfKind, type VideoSelection } from "./video";

export type SettingGroupId = "input" | "selection" | "pageLayout" | "output" | "saving" | "run";
type SettingLevel = "everyday" | "all" | "later";
export type Setting = {
  id: string;
  group: SettingGroupId;
  level: SettingLevel;
  flags: readonly string[];
  ipc: readonly string[];
  label?: TKey;
  why?: TKey;
};

export const SETTING_GROUPS = [
  ["input", "groupInput"],
  ["selection", "groupSelection"],
  ["pageLayout", "groupPageLayout"],
  ["output", "groupOutput"],
  ["saving", "groupSaving"],
  ["run", "groupRun"],
] as const satisfies readonly (readonly [SettingGroupId, TKey])[];

export const SETTINGS = [
  { id: "separator", group: "input", level: "everyday", flags: ["--delimiter"], ipc: ["dialect.delimiter"], label: "delimiter", why: "whySeparator" },
  { id: "encoding", group: "input", level: "everyday", flags: ["--input-encoding"], ipc: ["dialect.encoding"], label: "inputEncoding", why: "whyEncoding" },
  { id: "firstLine", group: "input", level: "everyday", flags: ["--no-header"], ipc: ["dialect.noHeader"], label: "noHeader", why: "whyFirstLine" },
  { id: "quote", group: "input", level: "all", flags: ["--quote"], ipc: ["dialect.quote"], label: "quote", why: "whyQuote" },
  { id: "escape", group: "input", level: "all", flags: ["--escape"], ipc: ["dialect.escape"], label: "escape", why: "whyEscape" },
  { id: "comment", group: "input", level: "all", flags: ["--comment"], ipc: ["dialect.comment"], label: "comment", why: "whyComment" },
  { id: "fixedWidths", group: "input", level: "all", flags: ["--fixed-widths"], ipc: ["dialect.fixedWidths"], label: "fixedWidths", why: "whyFixedWidths" },
  { id: "columnTypes", group: "input", level: "all", flags: ["--all-strings", "--column-type"], ipc: ["dialect.allStrings", "extras.columnTypes"], label: "settingColumnTypes", why: "whyColumnTypes" },
  { id: "htmlTables", group: "input", level: "everyday", flags: ["--from"], ipc: [], label: "readHtmlTables", why: "whyHtmlTables" },
  { id: "sheet", group: "selection", level: "all", flags: ["--sheet"], ipc: ["sheet", "pdf.allSheets"], label: "sheet", why: "whySheet" },
  { id: "parts", group: "selection", level: "all", flags: ["--page"], ipc: ["pdf.allFrames"], label: "settingParts", why: "whyParts" },
  { id: "videoStream", group: "selection", level: "everyday", flags: ["--video-stream"], ipc: ["video.videoStream"], label: "videoStreamVideoField", why: "whyVideoStream" },
  { id: "audioStream", group: "selection", level: "everyday", flags: ["--audio-stream"], ipc: ["video.audioStream"], label: "videoStreamAudioField", why: "whyAudioStream" },
  { id: "pageSize", group: "pageLayout", level: "everyday", flags: ["--page-size"], ipc: ["pdf.pageSize"], label: "pdfPageSize", why: "whyPageSize" },
  { id: "margin", group: "pageLayout", level: "everyday", flags: ["--margin"], ipc: ["pdf.marginMm"], label: "settingMargin", why: "whyMargin" },
  { id: "orientation", group: "pageLayout", level: "all", flags: ["--orientation"], ipc: ["pdf.orientation"], label: "pdfOrientation", why: "whyOrientation" },
  { id: "repeatHeader", group: "pageLayout", level: "all", flags: ["--no-repeat-header"], ipc: ["pdf.repeatHeader"], label: "pdfRepeatHeader", why: "whyRepeatHeader" },
  { id: "pdfSheets", group: "pageLayout", level: "all", flags: ["--split-sheets"], ipc: [], label: "pdfSheets", why: "whyPdfSheets" },
  { id: "codec", group: "output", level: "everyday", flags: ["--codec"], ipc: ["codec"], label: "compression", why: "whyCodec" },
  { id: "zstdLevel", group: "output", level: "all", flags: ["--codec"], ipc: [], label: "settingZstdLevel", why: "whyZstdLevel" },
  { id: "rowGroupSize", group: "output", level: "all", flags: ["--row-group-size"], ipc: ["rowGroupSize"], label: "settingRowGroupSize", why: "whyRowGroupSize" },
  { id: "split", group: "output", level: "all", flags: ["--split-rows", "--split-by"], ipc: ["extras.split"], label: "splitSheets", why: "whySplit" },
  { id: "outputDelimiter", group: "output", level: "later", flags: ["--output-delimiter"], ipc: ["delimited.delimiter"] },
  { id: "outputHeader", group: "output", level: "later", flags: ["--output-no-header"], ipc: ["delimited.header"] },
  { id: "lineEnding", group: "output", level: "later", flags: ["--line-ending"], ipc: ["delimited.lineEnding"] },
  { id: "quality", group: "output", level: "everyday", flags: ["--quality"], ipc: ["image.quality"], label: "audioQuality", why: "whyQuality" },
  { id: "pngPreset", group: "output", level: "all", flags: ["--png-preset"], ipc: ["image.pngPreset"], label: "pngPreset", why: "whyPngPreset" },
  { id: "stripMetadata", group: "output", level: "all", flags: ["--strip-metadata"], ipc: ["image.stripMetadata"], label: "imageStripMetadata", why: "whyStripMetadata" },
  { id: "slideDpi", group: "output", level: "later", flags: ["--dpi"], ipc: ["extras.slideDpi"] },
  { id: "svgSize", group: "output", level: "all", flags: ["--svg-size"], ipc: ["image.svgSize"], label: "svgSize", why: "whySvgSize" },
  { id: "archiveLevel", group: "output", level: "later", flags: ["--archive-level"], ipc: ["extras.archiveLevel"] },
  { id: "audioQuality", group: "output", level: "everyday", flags: ["--audio-quality"], ipc: ["audio.quality"], label: "audioQuality", why: "whyAudioQuality" },
  { id: "sampleRate", group: "output", level: "all", flags: ["--sample-rate"], ipc: ["audio.sampleRate"], label: "audioSampleRate", why: "whySampleRate" },
  { id: "channels", group: "output", level: "all", flags: ["--channels"], ipc: ["audio.channels"], label: "audioChannels", why: "whyChannels" },
  { id: "flacLevel", group: "output", level: "everyday", flags: ["--flac-level"], ipc: ["audio.flacLevel"], label: "audioFlacLevel", why: "whyFlacLevel" },
  { id: "auEncoding", group: "output", level: "everyday", flags: ["--au-encoding"], ipc: ["audio.auEncoding"], label: "audioAuEncoding", why: "whyAuEncoding" },
  { id: "saveTo", group: "saving", level: "everyday", flags: ["--output-dir"], ipc: ["extras.saving"], label: "saveTo", why: "whySaveTo" },
  { id: "ifExists", group: "saving", level: "everyday", flags: ["--overwrite"], ipc: [], label: "ifExists", why: "whyIfExists" },
  { id: "keepPartial", group: "run", level: "all", flags: ["--keep-partial"], ipc: ["keepPartial"], label: "settingKeepPartial", why: "whyKeepPartial" },
  { id: "lossless", group: "run", level: "all", flags: ["--lossless"], ipc: ["image.lossless"], label: "settingLossless", why: "whyLossless" },
  { id: "failOnLoss", group: "run", level: "later", flags: ["--fail-on-loss"], ipc: ["extras.failOnLoss"] },
  { id: "verification", group: "run", level: "later", flags: ["--verify"], ipc: ["extras.verification"] },
] as const satisfies readonly Setting[];

export type SettingId = (typeof SETTINGS)[number]["id"];
type DrawnSetting = Extract<(typeof SETTINGS)[number], { label: TKey; why: TKey }>;

export type ShownSetting = Omit<DrawnSetting, "why"> & { why: TKey };

export const isDrawn = (row: (typeof SETTINGS)[number]): row is DrawnSetting => row.level !== "later";

export type SettingValues = {
  codec: string;
  image: ImageOptions;
  pdf: PdfOptions;
  audio: AudioOptions;
  dialect: Dialect;
  video: VideoSelection;
  zstdLevel: string;
  rowGroupSize: string;
  textByDefault: boolean;
  columnTypes: readonly ColumnTypeArg[];
  htmlTables: boolean;
  sheet: string;
  parts: boolean;
  keepPartial: boolean;
  split: Split | null;
};

type Hand = { set: (v: SettingValues) => boolean; reset: (v: SettingValues) => SettingValues };

const cutByLayout = (v: SettingValues): boolean => v.dialect.fixedWidths.trim() !== "";

const text = (field: "quote" | "escape" | "comment"): Hand => ({
  set: (v) => v.dialect[field] !== "",
  reset: (v) => ({ ...v, dialect: { ...v.dialect, [field]: "" } }),
});
const sound = (field: "sampleRate" | "channels"): Hand => ({
  set: (v) => v.audio[field] !== null,
  reset: (v) => ({ ...v, audio: { ...v.audio, [field]: null } }),
});

const HAND: Partial<Record<SettingId, Hand>> = {
  quote: text("quote"),
  escape: text("escape"),
  comment: text("comment"),
  fixedWidths: {
    set: cutByLayout,
    reset: (v) => (cutByLayout(v) ? { ...v, dialect: { ...v.dialect, fixedWidths: "", allStrings: v.textByDefault } } : v),
  },
  columnTypes: {
    set: (v) => (!cutByLayout(v) && v.dialect.allStrings !== v.textByDefault) || v.columnTypes.length > 0,
    reset: (v) => ({ ...v, columnTypes: NO_TYPES, dialect: { ...v.dialect, allStrings: v.textByDefault } }),
  },
  htmlTables: { set: (v) => v.htmlTables, reset: (v) => ({ ...v, htmlTables: false }) },
  sheet: { set: (v) => v.sheet !== "", reset: (v) => ({ ...v, sheet: "" }) },
  parts: { set: (v) => v.parts, reset: (v) => ({ ...v, parts: false }) },
  orientation: {
    set: (v) => v.pdf.orientation !== DEFAULT_PDF_OPTIONS.orientation,
    reset: (v) => ({ ...v, pdf: { ...v.pdf, orientation: DEFAULT_PDF_OPTIONS.orientation } }),
  },
  repeatHeader: {
    set: (v) => v.pdf.repeatHeader !== DEFAULT_PDF_OPTIONS.repeatHeader,
    reset: (v) => ({ ...v, pdf: { ...v.pdf, repeatHeader: DEFAULT_PDF_OPTIONS.repeatHeader } }),
  },
  pdfSheets: {
    set: (v) => v.pdf.sheets !== DEFAULT_PDF_OPTIONS.sheets,
    reset: (v) => ({ ...v, pdf: { ...v.pdf, sheets: DEFAULT_PDF_OPTIONS.sheets } }),
  },
  zstdLevel: {
    set: (v) => clampZstdLevel(v.zstdLevel) !== ZSTD_DEFAULT_LEVEL,
    reset: (v) => ({ ...v, zstdLevel: String(ZSTD_DEFAULT_LEVEL) }),
  },
  rowGroupSize: {
    set: (v) => clampRowGroupSize(v.rowGroupSize) !== ROW_GROUP_SIZE_DEFAULT,
    reset: (v) => ({ ...v, rowGroupSize: String(ROW_GROUP_SIZE_DEFAULT) }),
  },
  pngPreset: { set: (v) => !!v.image.pngPreset, reset: (v) => ({ ...v, image: { ...v.image, pngPreset: undefined } }) },
  stripMetadata: { set: (v) => !v.image.stripMetadata, reset: (v) => ({ ...v, image: { ...v.image, stripMetadata: true } }) },
  svgSize: { set: (v) => !!v.image.svgSize, reset: (v) => ({ ...v, image: { ...v.image, svgSize: undefined } }) },
  sampleRate: sound("sampleRate"),
  channels: sound("channels"),
  split: { set: (v) => v.split !== null, reset: (v) => ({ ...v, split: null }) },
  keepPartial: { set: (v) => v.keepPartial, reset: (v) => ({ ...v, keepPartial: false }) },
  lossless: { set: (v) => v.image.lossless, reset: (v) => ({ ...v, image: { ...v.image, lossless: false } }) },
  separator: { set: (v) => v.dialect.delimiter !== "", reset: (v) => ({ ...v, dialect: { ...v.dialect, delimiter: "" } }) },
  encoding: { set: (v) => v.dialect.encoding !== "", reset: (v) => ({ ...v, dialect: { ...v.dialect, encoding: "" } }) },
  firstLine: { set: (v) => v.dialect.noHeader, reset: (v) => ({ ...v, dialect: { ...v.dialect, noHeader: false } }) },
  videoStream: { set: (v) => v.video.videoStream !== null, reset: (v) => ({ ...v, video: { ...v.video, videoStream: null } }) },
  audioStream: { set: (v) => v.video.audioStream !== null, reset: (v) => ({ ...v, video: { ...v.video, audioStream: null } }) },
  pageSize: {
    set: (v) => v.pdf.pageSize !== DEFAULT_PDF_OPTIONS.pageSize,
    reset: (v) => ({ ...v, pdf: { ...v.pdf, pageSize: DEFAULT_PDF_OPTIONS.pageSize } }),
  },
  margin: {
    set: (v) => v.pdf.marginMm !== DEFAULT_PDF_OPTIONS.marginMm,
    reset: (v) => ({ ...v, pdf: { ...v.pdf, marginMm: DEFAULT_PDF_OPTIONS.marginMm } }),
  },
  codec: { set: (v) => v.codec !== "snappy", reset: (v) => ({ ...v, codec: "snappy" }) },
  quality: {
    set: (v) => v.image.quality !== IMAGE_QUALITY_DEFAULT,
    reset: (v) => ({ ...v, image: { ...v.image, quality: IMAGE_QUALITY_DEFAULT } }),
  },
  audioQuality: { set: (v) => v.audio.quality !== null, reset: (v) => ({ ...v, audio: { ...v.audio, quality: null } }) },
  flacLevel: { set: (v) => v.audio.flacLevel !== null, reset: (v) => ({ ...v, audio: { ...v.audio, flacLevel: null } }) },
  auEncoding: {
    set: (v) => v.audio.auEncoding !== null && v.audio.auEncoding !== "pcm",
    reset: (v) => ({ ...v, audio: { ...v.audio, auEncoding: null } }),
  },
};

const DEFAULT_NAMES: Record<DrawnSetting["id"], (t: Translator) => string> = {
  separator: (t) => t("defaultDetected"),
  encoding: (t) => t("defaultDetected"),
  firstLine: (t) => t("settingOff"),
  quote: () => '"',
  escape: (t) => t("defaultDoubledQuotes"),
  comment: (t) => t("defaultNone"),
  fixedWidths: (t) => t("defaultNone"),
  columnTypes: (t) => t("typesDetected"),
  htmlTables: (t) => t("settingOff"),
  sheet: (t) => t("defaultFirst"),
  parts: (t) => t("settingOff"),
  videoStream: (t) => t("defaultFirst"),
  audioStream: (t) => t("defaultFirst"),
  pageSize: (t) => t("pdfPageSizeOriginal"),
  margin: (t) => t("planMarginNoneSaid"),
  orientation: (t) => t("pdfOrientationAuto"),
  repeatHeader: (t) => t("settingOn"),
  pdfSheets: (t) => t("pdfSheetsCombined"),
  codec: () => "snappy",
  zstdLevel: () => String(ZSTD_DEFAULT_LEVEL),
  rowGroupSize: () => String(ROW_GROUP_SIZE_DEFAULT),
  split: (t) => t("splitOneSheet"),
  quality: () => String(IMAGE_QUALITY_DEFAULT),
  pngPreset: (t) => t("pngPresetFast"),
  stripMetadata: (t) => t("settingOn"),
  svgSize: (t) => t("defaultOwnSize"),
  audioQuality: (t) => t("audioQualityDefault"),
  sampleRate: (t) => t("audioKeepSource"),
  channels: (t) => t("audioKeepSource"),
  flacLevel: () => String(FLAC_LEVEL_DEFAULT),
  auEncoding: () => "PCM",
  saveTo: (t) => t("planNextToOriginal"),
  ifExists: (t) => t("ifExistsNumber"),
  keepPartial: (t) => t("settingOff"),
  lossless: (t) => t("settingOff"),
};

export const defaultName = (id: SettingId, t: Translator): string => DEFAULT_NAMES[id as DrawnSetting["id"]](t);

export const setByHand = (ids: readonly SettingId[], values: SettingValues): SettingId[] =>
  ids.filter((id) => HAND[id]?.set(values));

export const presetHolds = (ids: readonly SettingId[]): boolean => ids.some((id) => id !== "stripMetadata");

export const resetSettings = (ids: readonly SettingId[], values: SettingValues): SettingValues =>
  ids.reduce((next, id) => HAND[id]?.reset(next) ?? next, values);

export const AUDIO_ROWS: Record<AudioControl, SettingId> = {
  quality: "audioQuality",
  sampleRate: "sampleRate",
  channels: "channels",
  flacLevel: "flacLevel",
  auEncoding: "auEncoding",
};

export function unreadSettings(format: string): ShownSetting[] {
  const on: SettingId[] = ["encoding"];
  if (!isCaptionFormat(format)) on.push("firstLine");
  if (!isCaptionFormat(format) && format !== "fwf") on.push("separator", "quote", "escape", "comment", "columnTypes");
  if (isFixedWidthFormat(format)) on.push("fixedWidths");
  return SETTINGS.filter(isDrawn)
    .filter((setting) => on.includes(setting.id))
    .map((setting) => (setting.id === "columnTypes" ? { ...setting, why: "whyColumnTypesUnread" } : setting));
}

export function routeSettings(
  info: DesktopInspection,
  target: string,
  chosen: { allSheets: boolean; allFrames: boolean; codec: string },
): (typeof SETTINGS)[number][] {
  const on = new Set<SettingId>();
  const add = (when: unknown, ...ids: SettingId[]) => when && ids.forEach((id) => on.add(id));
  const dialect = DIALECT_FORMATS.includes(info.format) || info.format === "fwf";
  const table = target === "pdf" && printsTable(info.format);
  const collection = slidesNeedOption(info, target) || membersNeedOption(info, target);
  add(dialect || CAPTION_FORMATS.includes(info.format) || info.textReading, "encoding");
  add(dialect, "firstLine", "columnTypes");
  add(dialect && info.format !== "fwf", "separator", "quote", "escape", "comment");
  add(info.format === "plaintext", "encoding", "separator");
  add(isFixedWidthFormat(info.format), "fixedWidths");
  add(info.format === "html" || info.format === HTML_TABLES, "htmlTables");
  add(info.sheetNames.length > 1, "sheet");
  add(collection || framesNeedOption(info, target), "parts");
  add(collection && chosen.allFrames, "keepPartial");
  add(info.video && !isAudioTarget(target) && streamsOfKind(info.video, "video").length > 1, "videoStream");
  add(info.video && streamsOfKind(info.video, "audio").length > 1, "audioStream");
  add(info.format === "svg" && (target === "png" || target === "pdf"), "svgSize");
  add(target === "pdf" && (info.image || table), "pageSize", "margin");
  add(table, "orientation", "repeatHeader");
  add(table && chosen.allSheets, "pdfSheets");
  add(target === "parquet", "codec", "rowGroupSize");
  add(target === "parquet" && chosen.codec === "zstd", "zstdLevel");
  add(canSplit(info, target, chosen.allSheets), "split");
  add(isImageTarget(target), "lossless");
  add(usesQuality(target), "quality");
  add(target === "png", "pngPreset");
  add(carriesCameraData(info.format, target), "stripMetadata");
  if (isAudioTarget(target)) for (const control of audioControlsFor(target)) on.add(AUDIO_ROWS[control]);
  return SETTINGS.filter((setting) => on.has(setting.id));
}
