import {
  ALL_TARGETS,
  BETA_TARGETS,
  COMPRESSION_EXTENSIONS,
  DECOMPRESSED_INPUT_EXTENSIONS,
  EXT_TO_FORMAT,
  FAMILY_AVAILABILITY,
  INPUT_EXTENSIONS,
  KNOWN_UNSUPPORTED,
  OUTPUT_LABELS,
  TARGETS,
  TARGET_FAMILIES,
} from "./formats.generated";
import {
  DEFAULT_IMAGE_QUALITY,
  DEFAULT_ROW_GROUP_SIZE,
  DEFAULT_ZSTD_LEVEL,
  MAX_IMAGE_QUALITY,
  MAX_PDF_MARGIN_MM,
  MAX_ROW_GROUP_SIZE,
  MAX_ZSTD_LEVEL,
  MIN_IMAGE_QUALITY,
  MIN_ROW_GROUP_SIZE,
  MIN_ZSTD_LEVEL,
} from "./ipc.generated";
import { CAPTION_FORMATS, DIALECT_FORMATS, FIXED_WIDTH_FORMATS, baseName, type AudioControl, type AudioOptions } from "./state";
import type { TKey, Translator } from "./i18n";
import type { AppError, IconFit } from "./ipc.generated";

export {
  ALL_TARGETS,
  BETA_TARGETS,
  COMPRESSION_EXTENSIONS,
  DECOMPRESSED_INPUT_EXTENSIONS,
  EXT_TO_FORMAT,
  FAMILY_AVAILABILITY,
  INPUT_EXTENSIONS,
  TARGETS,
  TARGET_FAMILIES,
};

const EXTENSION_FORMATS: Readonly<Record<string, string>> = { ...EXT_TO_FORMAT, dat: "fwf" };

export const OPENED_EXTENSIONS = Object.keys(EXTENSION_FORMATS);

const NAME_KEYS: Readonly<Record<string, TKey>> = {
  txt: "formatText",
  "delimited-text": "formatDelimitedText",
  "plain-text": "formatPlainText",
  plaintext: "formatPlainText",
  fwf: "formatFixedWidth",
  htmltables: "formatHtmlTables",
};

const INPUT_NAMES: Readonly<Record<string, string>> = {
  xls: "Excel 97–2003",
  xlsb: "Excel (XLSB)",
  ods: "OpenDocument (ODS)",
  pdf: "PDF",
  avro: "Avro",
  orc: "ORC",
  sqlite: "SQLite",
  dbf: "dBase (DBF)",
  jpeg: "JPEG",
  asciidoc: "AsciiDoc",
  rtfd: "RTFD",
  textclipping: "Text clipping",
  stata: "Stata",
  vcard: "vCard",
  icalendar: "iCalendar",
  shapefile: "Shapefile",
  geopackage: "GeoPackage",
  oggvorbis: "Ogg Vorbis",
  threegp: "3GP",
  threeg2: "3G2",
  mpegts: "MPEG-TS",
  mpegps: "MPEG-PS",
  targz: "TAR.GZ",
  tarzst: "TAR.ZST",
  tarxz: "TAR.XZ",
  tarbz2: "TAR.BZ2",
  sevenz: "7Z",
};

const own = <T>(table: Readonly<Record<string, T>>, key: string): T | undefined =>
  Object.hasOwn(table, key) ? table[key] : undefined;

export function formatName(token: string, t: Translator): string {
  const key = own(NAME_KEYS, token);
  if (key) return t(key);
  return own(INPUT_NAMES, token) ?? own(OUTPUT_LABELS, token)?.replace(/^to /, "") ?? token.toUpperCase();
}

const SHORT_NAMES: Readonly<Record<string, string>> = {
  jpg: "JPG",
  jpeg: "JPG",
  xlsx: "XLSX",
  arrow: "Arrow",
  feather: "Arrow",
  vtt: "VTT",
  xls: "XLS",
  ttf: "TTF",
  otf: "OTF",
  gz: "GZ",
  bz2: "BZ2",
  zst: "ZST",
  rtfd: "RTFD",
  textclipping: "textClipping",
};

export function knownUnsupported(name: string) {
  const extension = /\.([^.\/]+)$/.exec(name)?.[1].toLowerCase();
  return KNOWN_UNSUPPORTED.find((entry) => entry.extensions.includes(extension ?? "")) ?? null;
}

export function formatShortName(token: string, t: Translator): string {
  const short = own(SHORT_NAMES, token);
  if (short) return short;
  const name = formatName(token, t);
  return /\(([^)]+)\)$/.exec(name)?.[1] ?? name;
}

export const CODECS = ["snappy", "zstd", "gzip", "lz4", "none"] as const;

export const familyOf = (target: string): string =>
  own(TARGET_FAMILIES, target) ?? "tabular";

export const isImageTarget = (target: string): boolean =>
  familyOf(target) === "image";

export const holdsVideoTags = (format: string): boolean =>
  familyOf(format) === "video" || format === "threegp" || format === "threeg2";

export const PICTURE_KEEPING_TARGETS = ["docx", "odt", "epub", "html", "pptx"];

const PICTURELESS_DOCUMENTS = ["markdown", "asciidoc", "rst", "plaintext"];

export const carriesCameraData = (from: string, to: string): boolean =>
  holdsVideoTags(from)
    ? holdsVideoTags(to) || (from !== "webm" && (to === "m4a" || to === "flac"))
    : PICTURE_KEEPING_TARGETS.includes(to) && !PICTURELESS_DOCUMENTS.includes(from);

export const IMAGE_QUALITY_MIN = MIN_IMAGE_QUALITY;
export const IMAGE_QUALITY_MAX = MAX_IMAGE_QUALITY;
export const IMAGE_QUALITY_DEFAULT = DEFAULT_IMAGE_QUALITY;

export function clampImageQuality(raw: string | number): number {
  const n = Math.round(Number(raw));
  if (!Number.isFinite(n)) return IMAGE_QUALITY_DEFAULT;
  return Math.min(IMAGE_QUALITY_MAX, Math.max(IMAGE_QUALITY_MIN, n));
}

export const PDF_MARGIN_MAX_MM = MAX_PDF_MARGIN_MM;

export function clampPdfMargin(raw: string | number): number {
  const n = Math.round(Number(raw));
  if (!Number.isFinite(n)) return 0;
  return Math.min(PDF_MARGIN_MAX_MM, Math.max(0, n));
}

export const isAudioTarget = (target: string): boolean =>
  familyOf(target) === "audio";

const AUDIO_TARGET_CONTROLS: Readonly<Record<string, readonly AudioControl[]>> = {
  wav: ["sampleRate", "channels"],
  aiff: ["sampleRate", "channels"],
  flac: ["sampleRate", "channels", "flacLevel"],
  au: ["auEncoding"],
};

export const audioControlsFor = (target: string): readonly AudioControl[] =>
  own(AUDIO_TARGET_CONTROLS, target) ?? [];

export const AUDIO_SAMPLE_RATES = [8000, 11025, 16000, 22050, 32000, 44100, 48000, 88200, 96000, 176400, 192000];

export const AUDIO_CHANNELS = [1, 2];

export const FLAC_LEVEL_DEFAULT = 5;
export const FLAC_LEVELS = [0, 1, 2, 3, 4, 5, 6, 7, 8];

export function needsAudioChoice(path: string, format: string, target: string, options: AudioOptions): boolean {
  if (!isAudioTarget(target) || format !== target || target === "caf" || formatExtension(path) === "aifc") return false;
  return !audioControlsFor(target).some((control) => options[control] !== null);
}

const LOSSY_ONLY_TARGETS = ["jpg", "gif"];

export const supportsLossless = (target: string): boolean =>
  isImageTarget(target) && !LOSSY_ONLY_TARGETS.includes(target);

export const usesQuality = (target: string): boolean => target === "jpg";

export const ZSTD_MIN_LEVEL = MIN_ZSTD_LEVEL;
export const ZSTD_MAX_LEVEL = MAX_ZSTD_LEVEL;
export const ZSTD_DEFAULT_LEVEL = DEFAULT_ZSTD_LEVEL;

export function clampZstdLevel(raw: string): number {
  const n = Math.round(Number(raw));
  if (!Number.isFinite(n)) return ZSTD_DEFAULT_LEVEL;
  return Math.min(ZSTD_MAX_LEVEL, Math.max(ZSTD_MIN_LEVEL, n));
}

export const ROW_GROUP_SIZE_MIN = MIN_ROW_GROUP_SIZE;
export const ROW_GROUP_SIZE_MAX = MAX_ROW_GROUP_SIZE;
export const ROW_GROUP_SIZE_DEFAULT = DEFAULT_ROW_GROUP_SIZE;

export function clampRowGroupSize(raw: string | number): number {
  const n = Math.round(Number(raw));
  if (!Number.isFinite(n)) return ROW_GROUP_SIZE_DEFAULT;
  return Math.min(ROW_GROUP_SIZE_MAX, Math.max(ROW_GROUP_SIZE_MIN, n));
}

export function formatExtension(path: string): string {
  const parts = baseName(path).split(".");
  if (parts.length < 2) return "";
  const last = parts[parts.length - 1].toLowerCase();
  if (!COMPRESSION_EXTENSIONS.includes(last)) return last;
  return parts.length >= 3 ? parts[parts.length - 2].toLowerCase() : "";
}

export const targetsFor = (format: string): string[] =>
  own(TARGETS, format) ?? ["parquet"];

export const printsTable = (format: string): boolean =>
  targetsFor(format).includes("pdf") && !targetsFor(format).some(isImageTarget);

export function isDelimitedPath(path: string): boolean {
  const format = own(EXT_TO_FORMAT, formatExtension(path));
  return format !== undefined && DIALECT_FORMATS.includes(format);
}

export const isCaptionFormat = (format: string | undefined): boolean =>
  format !== undefined && CAPTION_FORMATS.includes(format);

export const isFixedWidthFormat = (format: string | undefined): boolean =>
  format !== undefined && FIXED_WIDTH_FORMATS.includes(format);

const TEXT_OPTION_DETAIL_TAGS = [
  "not-utf8-delimited",
  "quoted-field-not-closed",
  "text-after-closing-quote",
];

export function textOptionCanFix(path: string, error: AppError): boolean {
  if (isCaptionFormat(pathFormat(path)))
    return error.kind === "invalid-data" && ["not-utf8", "not-utf8-delimited"].includes(error.fields.detailTag ?? "");
  if (!isDelimitedPath(path)) return false;
  if (error.kind === "duplicate-column") return true;
  if (error.kind !== "invalid-data") return false;
  const { detailTag = "", encoding = "" } = error.fields;
  return (
    TEXT_OPTION_DETAIL_TAGS.includes(detailTag) ||
    (detailTag === "not-utf8" && encoding.startsWith("utf-16"))
  );
}

export function compressionWrapperRefused(path: string): boolean {
  const parts = baseName(path).split(".");
  if (parts.length < 3) return false;
  const [inner, wrapper] = parts.slice(-2).map((part) => part.toLowerCase());
  return (
    COMPRESSION_EXTENSIONS.includes(wrapper) &&
    OPENED_EXTENSIONS.includes(inner) &&
    !DECOMPRESSED_INPUT_EXTENSIONS.includes(inner)
  );
}

export function hasSupportedExtension(path: string): boolean {
  return (
    OPENED_EXTENSIONS.includes(formatExtension(path)) &&
    !compressionWrapperRefused(path)
  );
}

export const betaRouteKey = (format: string, target: string): string => `${format}>${target}`;

export const isBetaRoute = (format: string, target: string): boolean =>
  own(BETA_TARGETS, format)?.includes(target) ?? false;

export const preferStable = (allowed: string[], isBeta: (target: string) => boolean): string =>
  allowed.find((target) => !isBeta(target)) ?? allowed[0];

export const betaRoutesFor = (formats: string[], target: string): string[] =>
  [...new Set(formats)].filter((format) => isBetaRoute(format, target)).map((format) => betaRouteKey(format, target));

export const pathFormat = (path: string): string | undefined => own(EXTENSION_FORMATS, formatExtension(path));

export const needsFixedWidths = (path: string): boolean => pathFormat(path) === "fwf";

const ICON_TARGETS = ["ico", "icns"] as const;

export type IconRefusal = { target: (typeof ICON_TARGETS)[number]; path: string; fit: IconFit };

export function iconRefusals(
  targets: readonly string[],
  paths: readonly string[],
  fits: ReadonlyMap<string, IconFit | null>,
): IconRefusal[] {
  return ICON_TARGETS.filter((target) => targets.includes(target)).flatMap((target) => {
    for (const path of paths) {
      const fit = fits.get(path);
      if (fit && !fit[target]) return [{ target, path, fit }];
    }
    return [];
  });
}

export const withoutRefusedIcons = (targets: string[], refusals: readonly IconRefusal[]): string[] =>
  targets.filter((target) => !refusals.some((refusal) => refusal.target === target));
