import { FLAC_LEVEL_DEFAULT, audioControlsFor, carriesCameraData, clampRowGroupSize, clampZstdLevel, familyOf, isAudioTarget, printsTable, supportsLossless } from "./formats";
import { ARCHIVE_LEVEL_RANGES } from "./formats.generated";
import type { Translator, TKey } from "./i18n";
import type { DesktopInspection, PresentationInspection } from "./ipc.generated";
import { membersNeedOption, separatorName } from "./messages";
import { formatNumber } from "./numbers";
import { setByHand, type SettingId, type SettingValues } from "./settingsRegistry";
import { channelsName } from "./stageFacts";
import { ALL_SHEETS, encodingName } from "./state";
import { canSplit, splitArg } from "./split";
import { streamsOfKind } from "./video";

export type PlanPart = { id: string; text: string; said: string; set: boolean; strong?: boolean };
export type Place = { parts: PlanPart[]; saved: string; changed: boolean; own?: boolean; title?: string };

type PlanInput = SettingValues & {
  info: DesktopInspection;
  target: string;
  allFrames: boolean;
};

const AU_NAMES: Record<string, string> = { pcm: "PCM", mulaw: "µ-law", alaw: "A-law" };
const PDF_TEXT = ["markdown", "html", "plain-text", "epub"];
const PCM = ["wav", "aiff", "caf"];
const MODELS: Record<string, TKey> = { stl: "planStlBinary", ply: "planPlyBinary", obj: "planObjText" };
const EMU_PER_MM = 36_000;

const WORDS = {
  separator: ({ dialect }, t) => t("planSeparator", { name: separatorName(dialect.delimiter, t) }),
  encoding: ({ dialect }, t) => t("planEncoding", { encoding: encodingName(dialect.encoding) }),
  firstLine: (_, t) => t("planFirstRow"),
  columnTypes: ({ dialect }, t) => t(dialect.allStrings ? "typesEveryText" : "typesNowDetected"),
  pageSize: ({ pdf }, t) => t(pdf.pageSize === "letter" ? "pdfPageSizeLetter" : "pdfPageSizeA4"),
  margin: ({ pdf }, t) => t("planMargin", { n: pdf.marginMm }),
  orientation: ({ pdf }, t) => t(pdf.orientation === "landscape" ? "planLandscape" : "planPortrait"),
  repeatHeader: (_, t) => t("planHeaderOnce"),
  codec: ({ codec }, t) => (codec === "none" ? t("planNoCompression") : t("planCodec", { codec })),
  zstdLevel: ({ zstdLevel }, t) => t("planZstdLevel", { n: clampZstdLevel(zstdLevel) }),
  rowGroupSize: ({ rowGroupSize }, t) => t("planRowGroupSize", { n: formatNumber(t.lang, clampRowGroupSize(rowGroupSize)) }),
  split: ({ split }, t) => (split?.by === "column" ? t("planSplitColumn", { column: split.column ?? "" }) : t("splitWhenFull")),
  quality: ({ image }, t) => t("planQuality", { n: image.quality }),
  pngPreset: ({ image }, t) => t(image.pngPreset === "best" ? "planPngBest" : "planPngBalanced"),
  stripMetadata: (_, t) => t("planTagsKept"),
  sampleRate: ({ audio }, t) => t("audioHertz", { rate: audio.sampleRate ?? 0 }),
  channels: ({ audio }, t) => channelsName(audio.channels ?? 0, t),
  flacLevel: ({ audio }, t) => t("planFlacLevel", { n: audio.flacLevel ?? FLAC_LEVEL_DEFAULT }),
  auEncoding: ({ audio }) => AU_NAMES[audio.auEncoding ?? "pcm"],
  lossless: (_, t) => t("planLossless"),
} satisfies Partial<Record<SettingId, (values: SettingValues, t: Translator) => string>>;

type Worded = keyof typeof WORDS;

const settingPart = (id: Worded, values: SettingValues, t: Translator): PlanPart => {
  const text = WORDS[id](values, t);
  return { id, text, said: text, set: setByHand([id], values).length > 0 };
};

export const setParts = (ids: readonly SettingId[], values: SettingValues, t: Translator): PlanPart[] =>
  setByHand(ids, values).map((id) => settingPart(id as Worded, values, t));

function slideSize(deck: PresentationInspection, t: Translator): string | null {
  const { slideWidthEmu: width, slideHeightEmu: height } = deck;
  if (!width || !height) return null;
  const mm = (emu: number) => formatNumber(t.lang, Math.round(emu / EMU_PER_MM));
  return t("planMillimetres", { width: mm(width), height: mm(height) });
}

export function planParts(input: PlanInput, t: Translator): PlanPart[] {
  const { info, target } = input;
  const parts: PlanPart[] = [];
  const hand = (id: SettingId) => setByHand([id], input).length > 0;
  const say = (id: string, text: string, set = false, said = text) => parts.push({ id, text, said, set });
  const fixed = (key: TKey, said: TKey = key) => say(key, t(key), false, t(said));
  const setting = (id: Worded) => parts.push(settingPart(id, input, t));
  const family = familyOf(target);
  const audioStreams = info.video ? streamsOfKind(info.video, "audio") : [];

  if ((info.format === "cbz" || info.format === "cb7") && target === "pdf") fixed("planComicPdf");
  else if (target === "pdf" && (info.image || printsTable(info.format))) {
    const { pageSize } = input.pdf;
    const a4 = pageSize === "a4" || (pageSize === "original" && printsTable(info.format));
    say(
      "pageSize",
      a4 ? t("pdfPageSizeA4") : pageSize === "letter" ? t("pdfPageSizeLetter") : t("planPageOriginal"),
      hand("pageSize"),
    );
    if (hand("margin")) setting("margin");
    else fixed("planMarginNone", "planMarginNoneSaid");
    if (printsTable(info.format) && hand("orientation")) setting("orientation");
  } else if (info.pdf && target === "docx") fixed("planPdfDocx", "planPdfDocxSaid");
  else if (info.pdf && PDF_TEXT.includes(target)) fixed("planPdfText");
  else if (info.pdf && family === "tabular") {
    if (target === "xlsx") fixed("planPdfXlsx");
    else if (input.sheet !== "" && input.sheet !== ALL_SHEETS) fixed("planPdfChosenTable");
    else if (target === "ods") fixed("planPdfXlsx");
    else fixed(input.sheet === ALL_SHEETS ? "planPdfTable" : "planPdfFirstTable");
  }
  else if (info.format === "markdown" && target === "docx") fixed("planMdDocx", "planMdDocxSaid");
  else if (info.presentation && (target === "pdf" || target === "pptx")) {
    const size = slideSize(info.presentation, t);
    const [plain, sized] = target === "pdf" ? (["planDeckPdf", "planDeckPdfSized"] as const) : (["planDeckPptx", "planDeckPptxSized"] as const);
    if (size) say("slideSize", t(sized, { size }));
    else fixed(plain);
  }
  else if (info.family === "document" && family === "document") fixed("planDocument");
  else if (target === "parquet") setting("codec");
  else if (target === "jpg") setting("quality");
  else if (target === "gif") fixed("planGif");
  else if (info.format === "svg" && target === "png" && input.image.svgSize) {
    say("svgSize", t("planSize", { size: input.image.svgSize }), true);
  } else if (supportsLossless(target) && info.image && input.image.lossless) {
    fixed("planLossless", "planLosslessSaid");
  } else if (isAudioTarget(target)) {
    if (audioStreams.length > 1) {
      say("audioStream", t("planStream", { n: input.video.audioStream ?? audioStreams[0].index }), hand("audioStream"));
    }
    if (target === "flac") setting("flacLevel");
    else if (target === "au") setting("auEncoding");
    else if (PCM.includes(target)) fixed("planPcm");
    parts.push(...setParts((["sampleRate", "channels"] as const).filter((id) => audioControlsFor(target).includes(id)), input, t));
  } else if (info.video && family === "video") fixed("planRemux");
  else if (info.font) fixed(input.allFrames && membersNeedOption(info, target) ? "planMembersAll" : "planFont");
  else if (target in MODELS) fixed(MODELS[target]);
  else if (target === "tar") fixed("planNotCompressed");
  else if (Object.hasOwn(ARCHIVE_LEVEL_RANGES, target)) {
    say("archiveLevel", t("planLevel", { n: ARCHIVE_LEVEL_RANGES[target].default }));
  }

  if (hand("split") && canSplit(info, target, input.sheet === ALL_SHEETS) && splitArg(input.split)) setting("split");
  if (input.columnTypes.length > 0) say("columnTypes", t("planTypesPerColumn"), true);
  if (hand("encoding")) setting("encoding");
  if (hand("stripMetadata") && carriesCameraData(info.format, target)) setting("stripMetadata");
  return parts;
}

export function planName(parts: readonly PlanPart[], choosable: boolean, t: Translator, place?: Place): string {
  if (parts.length === 0) {
    if (!place?.changed) return t("planAriaBare");
    const texts = place.parts.map((part) => part.text).join(t("listSeparator"));
    return t("planAriaPlace", { place: place.own ? place.saved : texts });
  }
  const said = parts.map((part) => (part.set ? t("planSetByYou", { part: part.said }) : part.said)).join(t("listSeparator"));
  const saved = place?.saved ?? t("planSaved");
  if (place?.own) return t(choosable ? "planAriaOwn" : "planAriaFixedOwn", { parts: said, saved });
  return t(choosable ? "planAria" : "planAriaFixed", { parts: said, saved });
}
