import { formatShortName } from "./formats";
import { AUDIO_TARGET_KEEPS, MODEL_TARGET_KEEPS } from "./formats.generated";
import { capitalized, type Translator, type TKey } from "./i18n";
import type { AudioInspection, DesktopInspection, ModelInspection, PresentationInspection } from "./ipc.generated";
import { hasAlpha } from "./messages";
import { displayName } from "./names";
import { formatNumber } from "./numbers";
import { clockText, formatBytes, type AudioOptions } from "./state";
import { COVER_FIELD } from "./tagNames";

const EXACT_RATIOS = [
  [16, 9],
  [4, 3],
  [16, 10],
] as const;

export function slideRatio(deck: PresentationInspection): string | null {
  const { slideWidthEmu: width, slideHeightEmu: height } = deck;
  if (!width || !height) return null;
  const ratio = EXACT_RATIOS.find(([w, h]) => width * h === height * w);
  return ratio ? `${ratio[0]}:${ratio[1]}` : null;
}

export const pixelSize = ({ width, height }: { width: number; height: number }, t: Translator): string =>
  t("outlinePixels", { width: String(width), height: String(height) });

export function kilohertz(rate: number, t: Translator): string {
  const digits = Math.min(3, String(rate / 1000).split(".")[1]?.length ?? 0);
  return t("audioKilohertz", { rate: formatNumber(t.lang, rate / 1000, digits) });
}

export function channelsName(channels: number, t: Translator): string {
  return channels === 1 ? t("channelsMono") : channels === 2 ? t("channelsStereo") : t("channelCount", { count: channels });
}

export function codecName(codec: string, bitDepth: number | null, t: Translator): string {
  return bitDepth === null ? codec : t("codecWithDepth", { codec, bits: bitDepth });
}

const CODEC_WORDS: Readonly<Record<string, TKey>> = {
  unreadable: "codecUnreadable",
  none: "codecNone",
  attachment: "codecAttachment",
  "private data": "codecPrivateData",
  "text subtitles": "codecTextSubtitles",
  "interactive graphics": "codecGraphics",
};

const CODEC_PHRASES: readonly (readonly [phrase: RegExp, key: TKey])[] = [
  [/^(.*) \(compressed or encrypted\)$/, "codecLocked"],
  [/^(.*) with several sample descriptions$/, "codecChanges"],
  [/^stream type (0x[0-9A-F]+)$/, "codecStreamType"],
  [/^MPEG-4 object (0x[0-9A-F]+)$/, "codecObjectType"],
];

const CODEC_NAMES: Readonly<Record<string, string>> = {
  "S_TEXT/UTF8": "SubRip",
  "S_TEXT/ASS": "ASS",
  "S_TEXT/SSA": "SSA",
  "S_TEXT/WEBVTT": "WebVTT",
  "S_HDMV/PGS": "PGS",
  "PGS subtitles": "PGS",
  S_VOBSUB: "VobSub",
  S_DVBSUB: "DVB",
  "DVB subtitles": "DVB",
  teletext: "Teletext",
  V_THEORA: "Theora",
  A_DTS: "DTS",
  A_TRUEHD: "Dolby TrueHD",
  "A_PCM/INT/LIT": "PCM",
  "A_PCM/INT/BIG": "PCM",
  "A_PCM/FLOAT/IEEE": "PCM",
};

export function codecWord(codec: string, t: Translator): string | null {
  for (const [phrase, key] of CODEC_PHRASES) {
    const named = phrase.exec(codec);
    if (named) return t(key, { codec: streamCodec(named[1], t) });
  }
  const key = own(CODEC_WORDS, codec);
  return key === undefined ? null : t(key);
}

export function streamCodec(codec: string, t: Translator): string {
  return codecWord(codec, t) ?? own(CODEC_NAMES, codec) ?? codec;
}

export function languageName(code: string, t: Translator): string {
  try {
    const name = new Intl.DisplayNames(t.lang, { type: "language", fallback: "none" }).of(code);
    return name ? capitalized(name, t.lang) : code;
  } catch {
    return code;
  }
}

export function spanClock(ms: number): string {
  const seconds = Math.floor(ms / 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${Math.floor(seconds / 3600)}:${pad(Math.floor((seconds % 3600) / 60))}:${pad(seconds % 60)}`;
}

export function colourWords(colorType: string, t: Translator, transparent = hasAlpha(colorType)): string[] {
  return [...(/^la?\d/i.test(colorType) ? [t("colourGreyscale")] : []), ...(transparent ? [t("colourTransparency")] : [])];
}

function facts(info: DesktopInspection, t: Translator, rows: boolean): { lead: string[]; rest: string[] } {
  const lead: string[] = [];
  const rest: string[] = [];
  if (info.presentation) {
    lead.push(t("slideCount", { count: info.presentation.slides }));
    const ratio = slideRatio(info.presentation);
    if (ratio) rest.push(ratio);
  } else if (info.video) {
    if (info.video.durationSeconds !== null) lead.push(clockText(info.video.durationSeconds));
    for (const [kind, key] of [
      ["video", "videoStreamCount"],
      ["audio", "audioStreamCount"],
    ] as const) {
      const count = info.video.streams.filter((stream) => stream.kind === kind).length;
      if (count > 0) rest.push(t(key, { count }));
    }
  } else if (info.subtitle) {
    lead.push(t("cueCount", { count: info.subtitle.cues }));
    if (info.subtitle.firstMs !== null && info.subtitle.lastMs !== null) {
      rest.push(t("cueSpan", { from: spanClock(info.subtitle.firstMs), to: spanClock(info.subtitle.lastMs) }));
    }
  } else if (info.archive) {
    const files = t("archiveFileCount", { count: info.archive.files });
    lead.push(
      info.archive.directories > 0
        ? t("archiveFilesInFolders", { files, folders: t("archiveFolderCount", { count: info.archive.directories }) })
        : files,
    );
    if (info.archive.encrypted) rest.push(t("archiveEncrypted"));
  } else if (info.font) {
    if (info.font.members !== undefined && info.font.members > 1) lead.push(t("fontCount", { count: info.font.members }));
    else if (info.font.glyphCount !== undefined) lead.push(t("glyphCount", { count: info.font.glyphCount }));
    if (info.font.family) rest.push(displayName(info.font.family));
    if (info.font.style) rest.push(displayName(info.font.style));
  } else if (info.model) {
    lead.push(t("triangleCount", { count: info.model.triangles }));
  } else if (info.pdf) {
    lead.push(t("pageCount", { count: info.pdf.pages }));
    if (info.pdf.tables > 0) rest.push(t("tableCount", { count: info.pdf.tables }));
    if (info.pdf.images > 0) rest.push(t("pictureCount", { count: info.pdf.images }));
    if (info.pdf.imageFallbackPages > 0) rest.push(t("scannedPageCount", { count: info.pdf.imageFallbackPages }));
  } else if (info.image) {
    lead.push(pixelSize(info.image, t));
    rest.push(...colourWords(info.image.colorType, t, info.image.transparent ?? undefined));
    if (info.image.frames > 1) rest.push(t(info.format === "tiff" ? "pageCount" : "frameCount", { count: info.image.frames }));
  } else if (info.audio) {
    if (info.audio.durationSeconds !== null) lead.push(clockText(info.audio.durationSeconds));
    rest.push(
      codecName(info.audio.codec, info.audio.bitDepth, t),
      kilohertz(info.audio.sampleRate, t),
      channelsName(info.audio.channels, t),
    );
  } else if (info.document) {
    if (info.document.tables > 0) rest.push(t("tableCount", { count: info.document.tables }));
    if (info.document.images > 0) rest.push(t("pictureCount", { count: info.document.images }));
    if (info.textReading) rest.push(info.textReading.encoding);
  } else if (info.family === "tabular") {
    if (rows && info.rowCount !== null) lead.push(t("rowCount", { count: info.rowCount }));
    rest.push(t("columnCount", { count: info.columns.length }));
  }
  return { lead, rest };
}

export function contentFacts(info: DesktopInspection, t: Translator): string[] {
  const { lead, rest } = facts(info, t, true);
  return [...lead, ...rest];
}

export function metaItems(info: DesktopInspection, t: Translator, rows = true): string[] {
  const { lead, rest } = facts(info, t, rows);
  return [formatShortName(info.format, t), ...lead, ...(info.fileBytes === null ? [] : [formatBytes(info.fileBytes, t.lang)]), ...rest];
}

const own = <T>(table: Readonly<Record<string, T>>, key: string): T | undefined =>
  Object.hasOwn(table, key) ? table[key] : undefined;

export function keepsEverySample(audio: AudioInspection, target: string, options: AudioOptions): boolean {
  const keeps = own(AUDIO_TARGET_KEEPS, target);
  if (!keeps || audio.lossy || audio.bitDepth === null) return false;
  if (options.sampleRate !== null || options.channels !== null || options.quality !== null) return false;
  if (options.auEncoding !== null && options.auEncoding !== "pcm") return false;
  const canBeFloat = audio.codec === "PCM" && audio.bitDepth === 32;
  return audio.bitDepth <= keeps.maxBitDepth && (!canBeFloat || keeps.maxBitDepth >= 64);
}

export function tagsLeftOut(audio: AudioInspection, target: string): string[] | null {
  const keeps = own(AUDIO_TARGET_KEEPS, target);
  if (!keeps) return null;
  const fields = [...(audio.tags ?? []).map((tag) => tag.field), ...(audio.coverBytes === undefined ? [] : [COVER_FIELD])];
  return fields.filter((field) => !keeps.tags.includes(field));
}

const MODEL_FEATURES = [
  ["normals", "modelNormals", (model: ModelInspection) => model.hasNormals],
  ["textureCoordinates", "modelTextureCoordinates", (model: ModelInspection) => model.hasTextureCoordinates],
  ["vertexColours", "modelVertexColours", (model: ModelInspection) => model.hasVertexColours],
  ["groups", "modelGroups", (model: ModelInspection) => model.groups > 0],
  ["materials", "modelMaterials", (model: ModelInspection) => model.materials > 0],
] as const satisfies readonly (readonly [keyof (typeof MODEL_TARGET_KEEPS)[string], TKey, (model: ModelInspection) => boolean])[];

export function modelKeeps(model: ModelInspection, target: string): { kept: TKey[]; leftOut: TKey[] } | null {
  const keeps = own(MODEL_TARGET_KEEPS, target);
  if (!keeps) return null;
  const present = MODEL_FEATURES.filter(([, , has]) => has(model));
  return {
    kept: present.filter(([feature]) => keeps[feature]).map(([, key]) => key),
    leftOut: present.filter(([feature]) => !keeps[feature]).map(([, key]) => key),
  };
}
