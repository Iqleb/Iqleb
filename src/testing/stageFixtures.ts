import type {
  ArchiveInspection,
  AudioInspection,
  DesktopInspection,
  FontInspection,
  ModelInspection,
  PresentationInspection,
  SubtitleInspection,
  VideoInspection,
  VideoStreamInspection,
} from "../ipc.generated";
import { inspection, picture } from "./inspection";

const stream = (over: Partial<VideoStreamInspection>): VideoStreamInspection => ({
  index: 0,
  kind: "video",
  codec: "h264",
  selected: true,
  bitrateBps: null,
  width: null,
  height: null,
  frameRate: null,
  rotationDegrees: null,
  colorRange: null,
  hdr: null,
  sampleRate: null,
  channels: null,
  editListSegments: 0,
  ...over,
});

export const movie = (over: Partial<VideoInspection> = {}): VideoInspection => ({
  container: "MOV",
  durationSeconds: 2311,
  bitrateBps: null,
  streams: [
    stream({ index: 0, kind: "video", codec: "h264", width: 1920, height: 1080, frameRate: { variable: false, fps: 25 } }),
    stream({ index: 1, kind: "audio", codec: "aac", sampleRate: 48_000, channels: 2, language: "eng" }),
    stream({ index: 2, kind: "audio", codec: "aac", sampleRate: 48_000, channels: 6 }),
  ],
  chapterCount: 0,
  metadataCount: 0,
  remuxTargets: [],
  ...over,
});

export const sound = (over: Partial<AudioInspection> = {}): AudioInspection => ({
  container: "WAV",
  codec: "PCM",
  lossy: false,
  durationSeconds: 65,
  sampleRate: 48_000,
  channels: 2,
  bitDepth: 24,
  bitrateBps: null,
  tagCount: 0,
  ...over,
});

export const captions = (over: Partial<SubtitleInspection> = {}): SubtitleInspection => ({
  cues: 486,
  firstMs: 4_000,
  lastMs: 2_311_000,
  encoding: "windows-1256",
  byteOrderMark: false,
  markup: [],
  timing: [],
  firstCues: [
    { startMs: 4_000, endMs: 6_500, text: "Good evening.", italic: false },
    { startMs: 7_120, endMs: 9_045, text: "مساء الخير", italic: true },
    { startMs: 3_723_004, endMs: 3_725_000, text: "<b>The end</b>", italic: false },
  ],
  ...over,
});

export const deck = (over: Partial<PresentationInspection> = {}): PresentationInspection => ({
  slides: 24,
  slideWidthEmu: 12_192_000,
  slideHeightEmu: 6_858_000,
  hiddenSlides: [7, 23],
  slidesWithNotes: [],
  masters: 1,
  layouts: 1,
  themes: 1,
  shapes: 0,
  pictures: 0,
  tables: 0,
  groups: 0,
  paragraphs: 0,
  rightToLeftParagraphs: 0,
  characters: 0,
  fonts: [],
  unsupported: [
    { kind: "chart", count: 3, slides: [5, 6, 12] },
    { kind: "smartart", count: 1, slides: [9] },
  ],
  textPreview: "",
  diagnostics: [],
  ...over,
});

export const zip = (over: Partial<ArchiveInspection> = {}): ArchiveInspection => ({
  format: "zip",
  entries: 2037,
  files: 1991,
  directories: 46,
  symlinks: 0,
  hardlinks: 0,
  special: 0,
  declaredBytes: 9_000_000,
  compressedBytes: 4_000_000,
  methods: ["deflate"],
  encrypted: false,
  topLevel: ["docs", "src", "tests", "assets"],
  topLevelTruncated: false,
  singleRoot: false,
  topLevelEntries: [
    { name: "docs", directory: true, files: 12, bytes: 40_960 },
    { name: "src", directory: true, files: 1500, bytes: 6_000_000 },
    { name: "tests", directory: true, files: 400, bytes: 2_000_000 },
    { name: "assets", directory: true, files: 79, bytes: 959_040 },
  ],
  ...over,
});

export const typeface = (over: Partial<FontInspection> = {}): FontInspection => ({
  format: "otf",
  outlines: "CFF",
  variable: false,
  tables: [],
  glyphCount: 1320,
  family: "Amiri",
  style: "Bold",
  ...over,
});

export const collection = (over: Partial<FontInspection> = {}): FontInspection => ({
  format: "ttc",
  outlines: "TrueType",
  variable: false,
  tables: [],
  members: 4,
  memberFonts: [
    { family: "Noto Sans", style: "Regular", outlines: "TrueType", glyphCount: 3200 },
    { family: "Noto Sans", style: "Bold", outlines: "TrueType", glyphCount: 3200 },
    { family: "Noto Serif", style: "Regular", outlines: "CFF", glyphCount: 2800 },
    { family: "Noto Serif", style: "Italic", outlines: "CFF" },
  ],
  ...over,
});

export const mesh = (over: Partial<ModelInspection> = {}): ModelInspection => ({
  triangles: 212_440,
  vertices: 106_300,
  objects: 1,
  groups: 3,
  materials: 2,
  hasNormals: true,
  hasTextureCoordinates: false,
  hasVertexColours: false,
  polygonsTriangulated: 0,
  ...over,
});

const column = (name: string) => ({ name, type: "string", arrowType: "Utf8" }) as DesktopInspection["columns"][number];

export const FAMILY_FIXTURES: Readonly<Record<string, DesktopInspection>> = {
  tabular: inspection({ columns: [column("city")], rowCount: 2, sample: [["Homs"], ["Aleppo"]], fileBytes: 2048 }),
  presentation: inspection({ format: "pptx", family: "presentation", fileBytes: 2048, presentation: deck() }),
  video: inspection({ format: "mov", family: "video", fileBytes: 2048, video: movie() }),
  audio: inspection({ format: "wav", family: "audio", fileBytes: 2048, audio: sound() }),
  subtitle: inspection({ format: "srt", family: "subtitle", fileBytes: 2048, subtitle: captions() }),
  archive: inspection({ format: "zip", family: "archive", fileBytes: 2048, archive: zip() }),
  font: inspection({ format: "otf", family: "font", fileBytes: 2048, font: typeface() }),
  model: inspection({ format: "obj", family: "model", fileBytes: 2048, model: mesh() }),
  image: inspection({ format: "png", family: "image", fileBytes: 2048, image: picture }),
  pdf: inspection({
    format: "pdf",
    family: "document",
    fileBytes: 2048,
    pdf: { pages: 3, positionedText: 0, tables: 0, images: 0, imageFallbackPages: 0, textPreview: "", diagnostics: [] },
  }),
};
