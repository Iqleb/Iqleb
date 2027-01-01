import {
  ALL_TARGETS,
  AUDIO_CHANNELS,
  AUDIO_SAMPLE_RATES,
  CODECS,
  FLAC_LEVELS,
  FAMILY_AVAILABILITY,
  clampImageQuality,
  clampPdfMargin,
  clampRowGroupSize,
  clampZstdLevel,
  audioControlsFor,
  familyOf,
  supportsLossless,
  targetsFor,
} from "./formats";
import {
  DEFAULT_AUDIO_OPTIONS,
  DEFAULT_PDF_OPTIONS,
  audioArgs,
  isAudioQuality,
  isAuEncoding,
  isPdfOrientation,
  isPdfPageSize,
  isPdfSheetMode,
  type AudioOptions,
  type ImageOptions,
  type PdfOptions,
  type PdfOrientation,
  type PdfPageSize,
  type PdfSheetMode,
} from "./state";
import { GUESSED_INPUTS, presetColumnTypes, type ColumnTypesDefault } from "./columnTypes";
import { READ_AS } from "./components/table/readAs";
import type { ColumnTypeArg, ReadAs } from "./ipc.generated";

export const PRESETS_VERSION = 3;
export const PRESET_NAME_MAX = 40;

export type PresetColumnSchema = {
  version: 1;
  columns: Record<string, ReadAs>;
};

type PresetOptions =
  | { kind: "tabular"; codec: string; zstdLevel: number; rowGroupSize: number }
  | { kind: "image"; quality: number; lossless: boolean; stripMetadata: boolean }
  | {
      kind: "pdf";
      pageSize: PdfPageSize;
      marginMm: number;
      orientation: PdfOrientation;
      repeatHeader: boolean;
      sheets: PdfSheetMode;
    }
  | ({ kind: "audio" } & AudioOptions)
  | { kind: "none" };

export type Preset = {
  id: string;
  name: string;
  target: string;
  options: PresetOptions;
  allStringsDefault?: boolean;
  columnTypesDefault?: ColumnTypesDefault;
  columnSchema?: PresetColumnSchema;
};

type PresetProblem = "target-removed" | "family-unavailable" | "options-mismatch";

type PresetSettings = {
  target: string;
  codec: string;
  zstdLevel: string;
  rowGroupSize: string;
  image: ImageOptions;
  pdf: PdfOptions;
  audio?: AudioOptions;
};

export type PresetApplication =
  | {
      ok: true;
      target: string;
      options: PresetOptions;
      columnTypesDefault?: ColumnTypesDefault;
      columnSchema?: PresetColumnSchema;
    }
  | { ok: false; problem: PresetProblem | "target-not-offered" };

type ParsedPresets = { presets: Preset[]; dropped: number; newer: boolean };

const expectedKind = (target: string): PresetOptions["kind"] => {
  if (target === "pdf") return "pdf";
  const family = familyOf(target);
  return family === "tabular" || family === "image" || family === "audio" ? family : "none";
};

export function captureOptions(settings: PresetSettings): PresetOptions {
  const kind = expectedKind(settings.target);
  if (kind === "tabular") {
    return {
      kind,
      codec: settings.codec,
      zstdLevel: clampZstdLevel(settings.zstdLevel),
      rowGroupSize: clampRowGroupSize(settings.rowGroupSize),
    };
  }
  if (kind === "image") {
    return {
      kind,
      quality: clampImageQuality(settings.image.quality),
      lossless: supportsLossless(settings.target) && settings.image.lossless,
      stripMetadata: settings.image.stripMetadata,
    };
  }
  if (kind === "pdf") {
    return {
      kind,
      pageSize: settings.pdf.pageSize,
      marginMm: clampPdfMargin(settings.pdf.marginMm),
      orientation: settings.pdf.orientation,
      repeatHeader: settings.pdf.repeatHeader,
      sheets: settings.pdf.sheets,
    };
  }
  if (kind === "audio") {
    const chosen = audioArgs(settings.audio ?? DEFAULT_AUDIO_OPTIONS, audioControlsFor(settings.target));
    return {
      kind,
      ...chosen,
      quality: isAudioQuality(chosen.quality) ? chosen.quality : null,
      auEncoding: isAuEncoding(chosen.auEncoding) ? chosen.auEncoding : null,
    };
  }
  return { kind };
}

type PresetImport = Pick<Preset, "allStringsDefault" | "columnTypesDefault">;

const importFor = (columnTypesDefault: ColumnTypesDefault): PresetImport => ({
  columnTypesDefault,
  allStringsDefault: columnTypesDefault === "text",
});

export const acceptsColumnSchema = (target: string): boolean =>
  target === "csv" || targetsFor("csv").includes(target);

export const captureImport = (target: string, columnTypesDefault: ColumnTypesDefault): PresetImport =>
  acceptsColumnSchema(target) ? importFor(columnTypesDefault) : {};

export function captureColumnSchema(
  target: string,
  format: string | null | undefined,
  columnTypes: readonly ColumnTypeArg[],
): PresetColumnSchema | undefined {
  if (!format || !GUESSED_INPUTS.includes(format) || !acceptsColumnSchema(target)) return undefined;
  const entries = columnTypes.filter((column) => column.name.length > 0 && READ_AS.includes(column.readAs));
  if (entries.length === 0) return undefined;
  return {
    version: 1,
    columns: Object.fromEntries(entries.map((column) => [column.name, column.readAs])),
  };
}

export function presetProblem(preset: Preset): PresetProblem | null {
  if (!ALL_TARGETS.includes(preset.target)) return "target-removed";
  if (!FAMILY_AVAILABILITY[familyOf(preset.target)]?.registeredOutput) return "family-unavailable";
  const { options } = preset;
  const legacyAudio = options.kind === "none" && familyOf(preset.target) === "audio";
  if (options.kind !== expectedKind(preset.target) && !legacyAudio) return "options-mismatch";
  if (options.kind === "image" && options.lossless && !supportsLossless(preset.target)) {
    return "options-mismatch";
  }
  return null;
}

export function applyPreset(preset: Preset, offered: string[]): PresetApplication {
  const problem = presetProblem(preset);
  if (problem) return { ok: false, problem };
  if (!offered.includes(preset.target)) return { ok: false, problem: "target-not-offered" };
  const columnTypesDefault = presetColumnTypes(preset);
  return {
    ok: true,
    target: preset.target,
    options: preset.options,
    ...(columnTypesDefault ? { columnTypesDefault } : {}),
    ...(preset.columnSchema ? { columnSchema: preset.columnSchema } : {}),
  };
}

export function checkPresetName(
  name: string,
  presets: Preset[],
  exceptId?: string,
): "empty" | "taken" | null {
  const trimmed = name.trim();
  if (trimmed === "") return "empty";
  const key = trimmed.toLowerCase();
  return presets.some((p) => p.id !== exceptId && p.name.toLowerCase() === key) ? "taken" : null;
}

const clipName = (name: string, length: number): string =>
  name.slice(0, length).replace(/[\ud800-\udbff]$/, "").trimEnd();

export const normalizePresetName = (name: string): string => clipName(name.trim(), PRESET_NAME_MAX);

export function mergePresets(stored: Preset[], added: Preset[]): Preset[] {
  return added.reduce((all, preset) => {
    let { name } = preset;
    for (let copy = 2; checkPresetName(name, all) === "taken"; copy += 1) {
      const suffix = ` (${copy})`;
      name = clipName(preset.name, PRESET_NAME_MAX - suffix.length) + suffix;
    }
    return [...all, { ...preset, name }];
  }, stored);
}

const importOf = (entry: Record<string, unknown>): PresetImport => {
  const columnTypesDefault = presetColumnTypes(entry);
  return columnTypesDefault ? importFor(columnTypesDefault) : {};
};

const isRecord = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);

const isPlainObject = (v: unknown): v is Record<string, unknown> =>
  isRecord(v) && (Object.getPrototypeOf(v) === Object.prototype || Object.getPrototypeOf(v) === null);

export function normalizeColumnSchema(raw: unknown): PresetColumnSchema | undefined {
  if (!isPlainObject(raw) || raw.version !== 1 || !isPlainObject(raw.columns)) return undefined;
  const entries = Object.entries(raw.columns);
  if (entries.length === 0) return undefined;
  if (!entries.every(([key, value]) => key.length > 0 && typeof value === "string" && READ_AS.includes(value as ReadAs))) {
    return undefined;
  }
  return {
    version: 1,
    columns: Object.fromEntries(entries) as Record<string, ReadAs>,
  };
}

function parseOptions(raw: unknown): PresetOptions | null {
  if (!isRecord(raw)) return null;
  if (raw.kind === "none") return { kind: "none" };
  if (raw.kind === "tabular") {
    if (typeof raw.codec !== "string" || !(CODECS as readonly string[]).includes(raw.codec)) return null;
    return {
      kind: "tabular",
      codec: raw.codec,
      zstdLevel: clampZstdLevel(String(raw.zstdLevel)),
      rowGroupSize: clampRowGroupSize(typeof raw.rowGroupSize === "number" ? raw.rowGroupSize : NaN),
    };
  }
  if (raw.kind === "image") {
    if (typeof raw.lossless !== "boolean" || typeof raw.stripMetadata !== "boolean") return null;
    return {
      kind: "image",
      quality: clampImageQuality(typeof raw.quality === "number" ? raw.quality : NaN),
      lossless: raw.lossless,
      stripMetadata: true,
    };
  }
  if (raw.kind === "pdf") {
    if (!isPdfPageSize(raw.pageSize)) return null;
    return {
      kind: "pdf",
      pageSize: raw.pageSize,
      marginMm: clampPdfMargin(typeof raw.marginMm === "number" ? raw.marginMm : NaN),
      orientation: isPdfOrientation(raw.orientation) ? raw.orientation : DEFAULT_PDF_OPTIONS.orientation,
      repeatHeader: typeof raw.repeatHeader === "boolean" ? raw.repeatHeader : DEFAULT_PDF_OPTIONS.repeatHeader,
      sheets: isPdfSheetMode(raw.sheets) ? raw.sheets : DEFAULT_PDF_OPTIONS.sheets,
    };
  }
  if (raw.kind === "audio") {
    const among = (values: number[], value: unknown) =>
      typeof value === "number" && values.includes(value) ? value : null;
    return {
      kind: "audio",
      sampleRate: among(AUDIO_SAMPLE_RATES, raw.sampleRate),
      channels: among(AUDIO_CHANNELS, raw.channels),
      flacLevel: among(FLAC_LEVELS, raw.flacLevel),
      quality: isAudioQuality(raw.quality) ? raw.quality : null,
      auEncoding: isAuEncoding(raw.auEncoding) ? raw.auEncoding : null,
    };
  }
  return null;
}

export function parsePresets(settings: Record<string, unknown>): ParsedPresets {
  const { presets: raw, presetsVersion: version } = settings;
  if (raw === undefined) return { presets: [], dropped: 0, newer: false };
  if (typeof version === "number" && version > PRESETS_VERSION) {
    return { presets: [], dropped: 0, newer: true };
  }
  if (!Array.isArray(raw)) return { presets: [], dropped: 1, newer: false };
  const presets: Preset[] = [];
  let dropped = 0;
  for (const entry of raw) {
    const options = isRecord(entry) ? parseOptions(entry.options) : null;
    if (
      !isRecord(entry) ||
      !options ||
      typeof entry.id !== "string" ||
      typeof entry.name !== "string" ||
      typeof entry.target !== "string" ||
      normalizePresetName(entry.name) === "" ||
      presets.some((p) => p.id === entry.id || p.name.toLowerCase() === normalizePresetName(entry.name as string).toLowerCase())
    ) {
      dropped += 1;
      continue;
    }
    const columnSchema = normalizeColumnSchema(entry.columnSchema);
    presets.push({
      id: entry.id,
      name: normalizePresetName(entry.name),
      target: entry.target,
      options,
      ...importOf(entry),
      ...(columnSchema ? { columnSchema } : {}),
    });
  }
  return { presets, dropped, newer: false };
}
