import { IMAGE_QUALITY_DEFAULT, ROW_GROUP_SIZE_DEFAULT, ZSTD_DEFAULT_LEVEL } from "../formats";
import type { DesktopInspection } from "../ipc.generated";
import { DEFAULT_AUDIO_OPTIONS, DEFAULT_PDF_OPTIONS, NO_DIALECT } from "../state";
import type { SettingValues } from "../settingsRegistry";
import { DEFAULT_VIDEO_SELECTION } from "../video";

export const inspection = (over: Partial<DesktopInspection> = {}): DesktopInspection => ({
  format: "csv",
  family: "tabular",
  columns: [],
  rowCount: null,
  sample: [],
  sheetNames: [],
  looksNonTabular: false,
  suggestedDelimiter: null,
  notes: [],
  statsScope: { source: "scan", rows: 0, complete: true },
  fileBytes: null,
  noteDetails: [],
  previewBlocks: [],
  image: null,
  document: null,
  pdf: null,
  ...over,
});

export const picture = { width: 800, height: 600, colorType: "RGB8", frames: 1 } as DesktopInspection["image"];

export const streams = (...kinds: ("video" | "audio")[]) =>
  ({ streams: kinds.map((kind, index) => ({ index, kind, codec: kind === "video" ? "h264" : "aac" })) }) as NonNullable<
    DesktopInspection["video"]
  >;

export const defaults = (over: Partial<SettingValues> = {}): SettingValues => ({
  codec: "snappy",
  image: { quality: IMAGE_QUALITY_DEFAULT, lossless: false, stripMetadata: true },
  pdf: DEFAULT_PDF_OPTIONS,
  audio: DEFAULT_AUDIO_OPTIONS,
  dialect: NO_DIALECT,
  video: DEFAULT_VIDEO_SELECTION,
  zstdLevel: String(ZSTD_DEFAULT_LEVEL),
  rowGroupSize: String(ROW_GROUP_SIZE_DEFAULT),
  textByDefault: false,
  columnTypes: [],
  htmlTables: false,
  sheet: "",
  parts: false,
  keepPartial: false,
  split: null,
  ...over,
});
