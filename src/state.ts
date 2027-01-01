import type {
  AppError,
  AudioArgs,
  BatchFileOutcome,
  ConvertOutcome,
  DialectArgs,
  DesktopInspection,
  DocumentConversionReport,
  FolderPlan,
  HistoryEntry,
  NoteDetail,
  PdfArgs,
  PlanItem,
  ProgressStage,
  SavingArgs,
} from "./ipc.generated";
import { isRtl, MESSAGES, type Lang, type Translator } from "./i18n";
import { formatNumber } from "./numbers";
import type { SettingValues } from "./settingsRegistry";

export type Dialect = {
  encoding: string;
  delimiter: string;
  quote: string;
  escape: string;
  comment: string;
  fixedWidths: string;
  noHeader: boolean;
  allStrings: boolean;
};

export const NO_DIALECT: Dialect = {
  encoding: "",
  delimiter: "",
  quote: "",
  escape: "",
  comment: "",
  fixedWidths: "",
  noHeader: false,
  allStrings: false,
};

export function dialectWithDefault(allStrings: boolean): Dialect {
  return { ...NO_DIALECT, allStrings };
}

export function dialectArgs(d: Dialect): DialectArgs {
  return {
    ...(d.encoding === "" ? {} : { encoding: d.encoding }),
    delimiter: d.delimiter === "" ? null : d.delimiter,
    quote: d.quote === "" ? null : d.quote,
    escape: d.escape === "" ? null : d.escape,
    comment: d.comment === "" ? null : d.comment,
    fixedWidths: d.fixedWidths.trim() === "" ? null : d.fixedWidths,
    noHeader: d.noHeader,
    allStrings: d.allStrings,
  };
}

export const DIALECT_FORMATS = ["csv", "tsv", "psv", "txt"];

export const HTML_TABLES = "htmltables";

export const holdsTables = (format: string): boolean => format === "sqlite" || format === HTML_TABLES;

export const CAPTION_FORMATS = ["srt", "vtt", "ass", "ssa", "lrc", "ttml", "sbv", "microdvd"];

export const FIXED_WIDTH_FORMATS = ["txt", "fwf", "plaintext"];

export const encodingName = (value: string): string => INPUT_ENCODINGS.find((each) => each.value === value)?.label ?? value;

export const INPUT_ENCODINGS = [
  { value: "utf-8", label: "UTF-8" },
  { value: "utf-16le", label: "UTF-16LE" },
  { value: "utf-16be", label: "UTF-16BE" },
  { value: "windows-874", label: "Windows-874" },
  { value: "windows-1250", label: "Windows-1250" },
  { value: "windows-1251", label: "Windows-1251" },
  { value: "windows-1252", label: "Windows-1252" },
  { value: "windows-1253", label: "Windows-1253" },
  { value: "windows-1254", label: "Windows-1254" },
  { value: "windows-1255", label: "Windows-1255" },
  { value: "windows-1256", label: "Windows-1256" },
  { value: "windows-1257", label: "Windows-1257" },
  { value: "iso-8859-6", label: "ISO-8859-6" },
  { value: "gbk", label: "GBK" },
  { value: "big5", label: "Big5" },
  { value: "cp437", label: "CP437" },
  { value: "cp720", label: "CP720" },
  { value: "cp737", label: "CP737" },
  { value: "cp850", label: "CP850" },
  { value: "cp852", label: "CP852" },
  { value: "cp857", label: "CP857" },
  { value: "cp860", label: "CP860" },
  { value: "cp861", label: "CP861" },
  { value: "cp862", label: "CP862" },
  { value: "cp863", label: "CP863" },
  { value: "cp864", label: "CP864" },
  { value: "cp865", label: "CP865" },
  { value: "cp866", label: "CP866" },
];

export type ImageOptions = {
  quality: number;
  lossless: boolean;
  stripMetadata: boolean;
  svgSize?: string;
  pngPreset?: string;
};

export const isSvgPath = (path: string): boolean => /\.svg$/i.test(path);

export const imageFor = (image: ImageOptions, paths: readonly string[]): ImageOptions =>
  !image.svgSize || paths.every(isSvgPath) ? image : { ...image, svgSize: undefined };

export const PDF_PAGE_SIZES = ["original", "a4", "letter"] as const;

export type PdfPageSize = (typeof PDF_PAGE_SIZES)[number];

export const PDF_ORIENTATIONS = ["auto", "portrait", "landscape"] as const;

export type PdfOrientation = (typeof PDF_ORIENTATIONS)[number];

export const PDF_SHEET_MODES = ["combined", "separate"] as const;

export type PdfSheetMode = (typeof PDF_SHEET_MODES)[number];

export type PdfOptions = {
  pageSize: PdfPageSize;
  marginMm: number;
  orientation: PdfOrientation;
  repeatHeader: boolean;
  sheets: PdfSheetMode;
};

export const DEFAULT_PDF_OPTIONS: PdfOptions = {
  pageSize: "original",
  marginMm: 0,
  orientation: "auto",
  repeatHeader: true,
  sheets: "combined",
};

export const isPdfPageSize = (value: unknown): value is PdfPageSize =>
  (PDF_PAGE_SIZES as readonly unknown[]).includes(value);

export const isPdfOrientation = (value: unknown): value is PdfOrientation =>
  (PDF_ORIENTATIONS as readonly unknown[]).includes(value);

export const isPdfSheetMode = (value: unknown): value is PdfSheetMode =>
  (PDF_SHEET_MODES as readonly unknown[]).includes(value);

export function pdfArgs(options: PdfOptions, allFrames = false, allSheets = false): PdfArgs {
  return {
    pageSize: options.pageSize,
    marginMm: options.marginMm,
    orientation: options.orientation,
    repeatHeader: options.repeatHeader,
    allFrames,
    allSheets,
  };
}

export const AUDIO_QUALITIES = ["small", "balanced", "high"] as const;

export type AudioQuality = (typeof AUDIO_QUALITIES)[number];

export const AU_ENCODINGS = ["pcm", "mulaw", "alaw"] as const;

export type AuEncoding = (typeof AU_ENCODINGS)[number];

export type AudioControl = "sampleRate" | "channels" | "flacLevel" | "quality" | "auEncoding";

export type AudioOptions = {
  sampleRate: number | null;
  channels: number | null;
  flacLevel: number | null;
  quality: AudioQuality | null;
  auEncoding: AuEncoding | null;
};

export const DEFAULT_AUDIO_OPTIONS: AudioOptions = {
  sampleRate: null,
  channels: null,
  flacLevel: null,
  quality: null,
  auEncoding: null,
};

export const isAudioQuality = (value: unknown): value is AudioQuality =>
  (AUDIO_QUALITIES as readonly unknown[]).includes(value);

export const isAuEncoding = (value: unknown): value is AuEncoding =>
  (AU_ENCODINGS as readonly unknown[]).includes(value);

export function audioArgs(options: AudioOptions, controls: readonly AudioControl[]): AudioArgs {
  const pick = <K extends AudioControl>(control: K) => (controls.includes(control) ? options[control] : null);
  return {
    sampleRate: pick("sampleRate"),
    channels: pick("channels"),
    flacLevel: pick("flacLevel"),
    quality: pick("quality"),
    auEncoding: pick("auEncoding"),
  };
}

export const ALL_SHEETS = "\0all";

export type BatchRowStatus = "converting" | "done" | "failed" | "cancelled" | "skipped";

export type BatchRow = {
  input: string;
  status: BatchRowStatus;
  outputPath: string | null;
  document: DocumentConversionReport | null;
  notes?: string[];
  noteDetails?: NoteDetail[];
  outputBytes?: number | null;
  error: AppError | null;
};

export type Phase =
  | { name: "idle" }
  | { name: "past"; entry: HistoryEntry }
  | { name: "inspecting"; path: string }
  | { name: "unread"; path: string; sheet: string | null; firstRead?: "proposes" | "keeps" }
  | { name: "ready"; path: string; info: DesktopInspection; sheet: string | null; lastOutcome?: "stopped" | "failed" }
  | {
      name: "converting";
      path: string;
      info: DesktopInspection;
      to: string;
      rows: number;
      percent: number | null;
      operationId: string;
      stage: ProgressStage | null;
      completedPages: number | null;
      totalPages: number | null;
      cancelRequested: boolean;
    }
  | {
      name: "done";
      path: string;
      info: DesktopInspection;
      to: string;
      outcome: ConvertOutcome;
      elapsedMs?: number;
      sheet?: string | null;
      options?: Record<string, string>;
      readBack?: DesktopInspection | null;
    }
  | {
      name: "sheets";
      path: string;
      info: DesktopInspection;
      to: string;
      sheets: string[];
      saveTo: string | null;
      finished: boolean;
      results: BatchFileOutcome[];
      operationId: string;
      cancelRequested: boolean;
    }
  | {
      name: "plan";
      root: string | null;
      plan: FolderPlan;
      keep: boolean;
      combine: boolean;
      everyFrame: boolean;
      together: readonly string[];
      kinds: Readonly<Record<string, string>>;
      files: Readonly<Record<string, string>>;
      items: readonly PlanItem[];
      kept: BatchFileOutcome[];
      written: ReadonlyMap<string, string>;
      underway: readonly string[];
      started: boolean;
      finished: boolean;
      results: BatchFileOutcome[];
      operationId: string | null;
      cancelRequested: boolean;
      elapsedMs?: number;
      saving?: SavingArgs;
      savedTo?: string | null;
      values?: SettingValues;
    }
  | {
      name: "frames";
      slides?: boolean;
      members?: boolean;
      keepPartial?: boolean;
      path: string;
      info: DesktopInspection;
      to: string;
      frames: string[];
      saveTo: string | null;
      finished: boolean;
      results: BatchFileOutcome[];
      operationId: string;
      cancelRequested: boolean;
    };

export function isBusy(p: Phase): boolean {
  return (
    p.name === "converting" ||
    (p.name === "plan" && p.started && !p.finished) ||
    ((p.name === "sheets" || p.name === "frames") && !p.finished)
  );
}

export function phaseScreen(p: Phase): string {
  if (p.name === "plan") return `${p.name}:${p.started}:${p.finished}`;
  if (p.name === "sheets" || p.name === "frames") return `${p.name}:${p.finished}`;
  if (p.name === "past") return `${p.name}:${p.entry.id}`;
  return p.name;
}

export function outcomeToRow(o: BatchFileOutcome): BatchRow {
  return {
    input: o.input,
    status: o.ok
      ? "done"
      : o.skipped
        ? "skipped"
        : o.error?.kind === "cancelled"
          ? "cancelled"
          : "failed",
    outputPath: o.outputPath ?? null,
    document: o.document ?? null,
    notes: o.notes,
    noteDetails: o.noteDetails,
    outputBytes: o.outputBytes,
    error: o.error ?? null,
  };
}

export function fanoutRows(phase: Extract<Phase, { name: "sheets" | "frames" }>): BatchRow[] {
  if (phase.finished) return phase.results.map(outcomeToRow);
  const byName = new Map(phase.results.map((o) => [o.input, o]));
  return (phase.name === "sheets" ? phase.sheets : phase.frames).map((name): BatchRow => {
    const o = byName.get(name);
    return o
      ? outcomeToRow(o)
      : { input: name, status: "converting", outputPath: null, document: null, error: null };
  });
}

export function slideLabels(count: number): string[] {
  const width = Math.max(3, String(count).length);
  return Array.from({ length: count }, (_, i) => String(i + 1).padStart(width, "0"));
}

const SIZE_UNIT_KEYS = ["sizeUnitKb", "sizeUnitMb", "sizeUnitGb", "sizeUnitTb"] as const;

export function formatBytes(bytes: number, lang: Lang): string {
  const size = plainBytes(bytes, lang);
  return isRtl(lang) ? `\u2066${size}\u2069` : size;
}

function plainBytes(bytes: number, lang: Lang): string {
  const messages = MESSAGES[lang] ?? MESSAGES.en;
  if (bytes < 1024) return `${bytes} ${messages.sizeUnitBytes}`;
  let value = bytes / 1024;
  let unit = 0;
  while (Number(value.toFixed(1)) >= 1024 && unit < SIZE_UNIT_KEYS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${formatNumber(lang, value, 1)} ${messages[SIZE_UNIT_KEYS[unit]]}`;
}

export function sizeChange(inputBytes: number, outputBytes: number, t: Translator): string | null {
  if (inputBytes <= 0 || outputBytes <= 0) return null;
  const change = Math.round((outputBytes / inputBytes - 1) * 100);
  if (change === 0) return null;
  return change < 0
    ? t("sizeSmaller", { percent: Math.min(99, -change) })
    : t("sizeLarger", { percent: change });
}

export function durationText(ms: number, t: Translator): string {
  if (ms < 1000) return t("durationUnderSecond");
  const seconds = Math.round(ms / 1000);
  if (seconds < 60) return t("durationSeconds", { count: seconds });
  return t("durationMinutes", { count: Math.round(seconds / 60) });
}

export function clockText(totalSeconds: number): string {
  const ms = Math.round(totalSeconds * 1000);
  if (ms > 0 && ms < 1000) return `0:00.${String(ms).padStart(3, "0")}`;
  const seconds = Math.round(totalSeconds);
  const pad = (n: number) => String(n).padStart(2, "0");
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  return hours > 0
    ? `${hours}:${pad(minutes)}:${pad(seconds % 60)}`
    : `${minutes}:${pad(seconds % 60)}`;
}

const WINDOWS_PATH = /^(?:[A-Za-z]:[\\/]|\\\\)/;

export function baseName(path: string): string {
  const i = WINDOWS_PATH.test(path) ? Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) : path.lastIndexOf("/");
  return i >= 0 ? path.slice(i + 1) : path;
}

