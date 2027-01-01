// AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-ipc-contract`.
//
// The desktop IPC contract: Tauri command/event names, the numeric constants
// a few controls are bounded by, every engine and desktop error kind, the note
// kinds that are a loss, and the DTOs the webview and this crate's commands
// exchange — rendered from their Rust definitions via ts-rs. See
// src-tauri/src/ipc_contract.rs.

// Tauri command names — `tauri::generate_handler!` in lib.rs.
export const COMMAND_INSPECT_FILE = "inspect_file";
export const COMMAND_CONVERT_FILE = "convert_file";
export const COMMAND_CANCEL_CONVERSION = "cancel_conversion";
export const COMMAND_CONVERT_SHEETS = "convert_sheets";
export const COMMAND_ESTIMATE_PDF_PAGES = "estimate_pdf_pages";
export const COMMAND_CONVERT_FRAMES = "convert_frames";
export const COMMAND_CONVERT_SLIDES = "convert_slides";
export const COMMAND_CONVERT_MEMBERS = "convert_members";
export const COMMAND_CONVERT_COMBINED_PDF = "convert_combined_pdf";
export const COMMAND_OPEN_OUTPUT_PATH = "open_output_path";
export const COMMAND_REVEAL_OUTPUT_PATH = "reveal_output_path";
export const COMMAND_LOAD_SETTINGS = "load_settings";
export const COMMAND_SAVE_SETTINGS = "save_settings";
export const COMMAND_FILE_SIZES = "file_sizes";
export const COMMAND_ICON_FITS = "icon_fits";
export const COMMAND_IMAGE_THUMBNAIL = "image_thumbnail";
export const COMMAND_PLAN_VIDEO = "plan_video";
export const COMMAND_PLAN_OUTPUT = "plan_output";
export const COMMAND_PLAN_PDF_PAGES = "plan_pdf_pages";
export const COMMAND_PLAN_SPLIT = "plan_split";
export const COMMAND_CHOOSE_OUTPUT_FOLDER = "choose_output_folder";
export const COMMAND_APP_INFO = "app_info";
export const COMMAND_TAKE_LAUNCH_PATHS = "take_launch_paths";
export const COMMAND_TAKE_LAUNCH_RESULT = "take_launch_result";
export const COMMAND_THIRD_PARTY_NOTICES = "third_party_notices";
export const COMMAND_LOAD_HISTORY = "load_history";
export const COMMAND_CLEAR_HISTORY = "clear_history";
export const COMMAND_REMOVE_HISTORY_ENTRIES = "remove_history_entries";
export const COMMAND_OPEN_SOURCE_PATH = "open_source_path";
export const COMMAND_REVEAL_SOURCE_PATH = "reveal_source_path";
export const COMMAND_CHOOSE_APP_FOR_PATH = "choose_app_for_path";
export const COMMAND_PLAN_FOLDER = "plan_folder";
export const COMMAND_PATH_KINDS = "path_kinds";
export const COMMAND_CONVERT_PLAN = "convert_plan";
export const COMMAND_ANNOUNCE = "announce";
export const COMMAND_OPEN_UPDATE_PAGE = "open_update_page";
export const COMMAND_FINDER_MENU_STATUS = "finder_menu_status";
export const COMMAND_SET_FINDER_MENU = "set_finder_menu";

// Tauri event names — the `app.emit(...)` calls in src-tauri/src.
export const EVENT_CONVERT_PROGRESS = "convert-progress";
export const EVENT_BATCH_FILE_DONE = "batch-file-done";
export const EVENT_PLAN_FILE_STARTED = "plan-file-started";
export const EVENT_HISTORY_CHANGED = "history-changed";
export const EVENT_LAUNCH_PATHS_CHANGED = "launch-paths-changed";

// Fields load_settings adds to the saved settings — settings.rs.
export const SETTINGS_KEPT_ASIDE_FIELD = "settingsKeptAside";

// Side island widths in CSS px, as settings.json stores them — settings.rs.
export const LIST_WIDTH = { field: "listWidth", min: 160, max: 440, default: 240 } as const;
export const PANEL_WIDTH = { field: "panelWidth", min: 280, max: 600, default: 380 } as const;

// Shared bounds — core/src/format.rs, core/src/convert.rs, core/src/fanout.rs.
export const MIN_ZSTD_LEVEL = 1;
export const MAX_ZSTD_LEVEL = 22;
export const DEFAULT_ZSTD_LEVEL = 3;
export const MIN_ROW_GROUP_SIZE = 1024;
export const MAX_ROW_GROUP_SIZE = 10000000;
export const DEFAULT_ROW_GROUP_SIZE = 122880;
export const MIN_IMAGE_QUALITY = 1;
export const MAX_IMAGE_QUALITY = 100;
export const DEFAULT_IMAGE_QUALITY = 90;
export const MAX_FANOUT_OUTPUTS = 10000;
export const MAX_PDF_MARGIN_MM = 50;

export const ERROR_KINDS = [
  "addon-changed",
  "addon-crashed",
  "addon-disabled",
  "addon-incompatible",
  "addon-output-rejected",
  "addon-protocol",
  "addon-refused",
  "addon-timeout",
  "app-file-failed",
  "app-file-locked",
  "archive-refused",
  "audio-refused",
  "cancelled",
  "conversion-running",
  "decompression-bomb",
  "document-refused",
  "duplicate-column",
  "empty-input",
  "excel-cell-length",
  "excel-column-limit",
  "excel-date-out-of-range",
  "excel-row-limit",
  "fanout-over-ceiling",
  "fanout-truncated",
  "fidelity-loss",
  "font-refused",
  "forbidden",
  "frame-index-out-of-range",
  "input-is-folder",
  "inside-output-folder",
  "internal",
  "invalid-csv-dialect",
  "invalid-data",
  "invalid-delimiter",
  "invalid-dialect-marker",
  "invalid-fixed-widths",
  "invalid-image-quality",
  "invalid-line-ending",
  "invalid-operation",
  "invalid-output-delimiter",
  "invalid-page-selector",
  "invalid-png-preset",
  "invalid-row-group-size",
  "invalid-svg-size",
  "invalid-zstd-level",
  "io",
  "json-field-limit",
  "json-record-limit",
  "json-schema-limit",
  "map-key-collision",
  "member-rolled-back",
  "missing-addon",
  "model-refused",
  "needs-memory",
  "no-application",
  "no-file-manager",
  "no-lossless-mode",
  "non-unicode-name",
  "not-yet-supported",
  "open-failed",
  "operation-in-progress",
  "output-folder-missing",
  "output-folder-not-a-folder",
  "output-folder-read-only",
  "output-is-input",
  "output-missing",
  "output-name-exhausted",
  "output-reservation-failed",
  "outside-output-folder",
  "outside-source-folder",
  "program-missing",
  "read-failed",
  "reveal-failed",
  "sandbox-unavailable",
  "schema-too-deep",
  "sheet-index-out-of-range",
  "sheet-not-found",
  "slide-rolled-back",
  "source-missing",
  "table-index-out-of-range",
  "table-not-found",
  "temporal-out-of-range",
  "unknown-codec",
  "unsupported-arrow-column",
  "unsupported-compressed-input",
  "unsupported-compressed-output",
  "unsupported-conversion",
  "unsupported-input",
  "unsupported-output-delimiter",
  "unsupported-parquet-column",
  "unsupported-streaming-output",
  "value-out-of-range",
  "verify-image-mismatch",
  "verify-mismatch",
  "verify-read-failed",
  "video-refused",
  "workbook-path-too-long",
  "write-failed",
] as const;

export type ErrorKind = (typeof ERROR_KINDS)[number];

export const LOSS_NOTE_KINDS: readonly NoteKind[] = [
  "sheetChosen",
  "transparencyFlattened",
  "colorProfileDropped",
  "typeNormalized",
  "serialDatesKept",
  "nonFiniteEmptied",
  "nonFiniteAsText",
  "integerPrecision",
  "decimalPrecision",
  "timestampPrecision",
  "emptyStringsAsNull",
  "emptyTableColumnsNotStored",
  "embeddedBinaryNotCarried",
  "audioResampled",
  "audioChannelsMixed",
  "audioBitDepthReduced",
  "audioTagsDropped",
  "audioGenerationLoss",
  "audioLossyEncode",
  "captionConstructsDropped",
  "svgFeaturesIgnored",
  "colorModeConverted",
  "missingGlyphs",
  "archiveSpecialDropped",
  "archiveHardlinksCopied",
  "archiveTimesRounded",
  "archiveTimesClamped",
  "archiveModesDropped",
  "archiveOwnersDropped",
  "archiveXattrsDropped",
  "videoStreamsDropped",
  "videoChaptersDropped",
  "videoMetadataDropped",
  "captionTimesRounded",
  "slideObjectsUnsupported",
  "slideContentNotDrawn",
  "geodataDropped",
  "comicEntriesIgnored",
  "rawPreviewOnly",
  "rawPreviewColourUntagged",
  "fontBlocksDropped",
  "pdfGraphicsNotReproduced",
  "videoStreamDamage",
  "audioFramesSkipped",
  "gifBytesSkipped",
  "modelFeaturesDropped",
  "timestampZoneDropped",
  "archiveDataAfterEnd",
  "audioEndMissing",
  "calendarPartsDropped",
  "valueDetailLost",
  "archiveUdfNotRead",
  "jsonListsLeftOut",
  "addonLoss",
  "labelsLeftOut",
  "captionTextAsMarkup",
  "audioSpeakersMoved",
  "contentLeftOut",
];

export type Family = "tabular" | "image" | "document" | "presentation" | "audio" | "video" | "subtitle" | "archive" | "font" | "model";

export type Maturity = "stable" | "beta";

export type InputFormat = "csv" | "tsv" | "psv" | "txt" | "plaintext" | "json" | "jsonl" | "msgpack" | "bson" | "cbor" | "xlsx" | "xls" | "xlsb" | "ods" | "pdf" | "docx" | "markdown" | "rtf" | "rtfd" | "textclipping" | "html" | "asciidoc" | "rst" | "epub" | "odt" | "fb2" | "ipynb" | "eml" | "mbox" | "parquet" | "avro" | "orc" | "arrow" | "sqlite" | "vcard" | "icalendar" | "dbf" | "fwf" | "stata" | "xpt" | "xml" | "htmltables" | "geojson" | "gpx" | "kml" | "kmz" | "shapefile" | "geopackage" | "png" | "jpeg" | "bmp" | "tiff" | "webp" | "gif" | "tga" | "pnm" | "qoi" | "ico" | "icns" | "wav" | "aiff" | "flac" | "mp3" | "oggvorbis" | "m4a" | "caf" | "au" | "svg" | "psd" | "raw" | "mp4" | "mov" | "mkv" | "webm" | "threegp" | "threeg2" | "m4v" | "mpegts" | "mpegps" | "srt" | "vtt" | "ass" | "ssa" | "lrc" | "ttml" | "sbv" | "microdvd" | "zip" | "tar" | "targz" | "tarzst" | "tarxz" | "tarbz2" | "gzip" | "zstd" | "xz" | "bzip2" | "lz4" | "cab" | "iso" | "sevenz" | "cbz" | "cb7" | "ttf" | "otf" | "woff" | "woff2" | "eot" | "ttc" | "otc" | "stl" | "obj" | "ply" | "pptx" | "odp";

export type UiType = "integer" | "float" | "string" | "boolean" | "timestamp" | "date" | "binary" | "nested";

export type ColumnInfo = { name: string, type: UiType, arrowType?: string, stats: ColumnStats, };

export type ColumnStats = { nullCount: number | null, min: string | null, max: string | null, distinct: number | null, distinctExact: boolean, };

export type StatsSource = "scan" | "metadata";

export type StatsScope = { source: StatsSource, rows: number, complete: boolean, gaps?: StatsGaps, };

export type StatsGaps = { scanned: Array<string>, leftOut: Array<LeftOut>, };

export type LeftOut = { column: string, reason: LeftOutReason, };

export type LeftOutReason = "scan-limit" | "scan-failed" | "footer-inexact";

export type ImageInspection = { width: number, height: number, colorType: string, frames: number, transparent?: boolean | null, };

export type IconFit = { width: number, height: number, ico: boolean, icns: boolean, };

export type AudioTag = { field: string, value: string, };

export type AudioInspection = { container: string, codec: string, lossy: boolean, durationSeconds: number | null, sampleRate: number, channels: number, bitDepth: number | null, bitrateBps: number | null, tagCount: number, tags?: Array<AudioTag>, coverBytes?: number, coverMime?: string, };

export type CuePreview = { startMs: number, endMs: number, text: string, italic: boolean, };

export type SubtitleInspection = { cues: number, firstMs: number | null, lastMs: number | null, encoding: string, byteOrderMark: boolean, markup: Array<CaptionCount>, timing: Array<CaptionCount>, firstCues?: Array<CuePreview>, };

export type CaptionCount = { key: string, label: string, count: number, };

export type TopLevelEntry = { name: string, directory: boolean, files: number, bytes: number, };

export type ArchiveInspection = { format: string, entries: number, files: number, directories: number, symlinks: number, hardlinks: number, special: number, declaredBytes: number, compressedBytes: number | null, methods: Array<string>, encrypted: boolean, topLevel: Array<string>, topLevelTruncated: boolean, singleRoot: boolean, topLevelEntries?: Array<TopLevelEntry>, };

export type Hdr = { pq: boolean, hlg: boolean, masteringDisplay: boolean, contentLightLevel: boolean, dolbyVision: boolean, };

export type FrameRateInspection = { variable: boolean, fps: number | null, };

export type VideoStreamInspection = { index: number, kind: string, codec: string, selected: boolean, bitrateBps: number | null, width: number | null, height: number | null, frameRate: FrameRateInspection | null, rotationDegrees: number | null, colorRange: string | null, hdr: Hdr | null, sampleRate: number | null, channels: number | null, editListSegments: number, language?: string, leftOutBy?: Array<string>, };

export type VideoInspection = { container: string, brand?: string, durationSeconds: number | null, bitrateBps: number | null, streams: Array<VideoStreamInspection>, chapterCount: number, metadataCount: number, remuxTargets: Array<string>, };

export type FontTableInfo = { tag: string, bytes: number, };

export type FontMemberInfo = { family?: string, style?: string, outlines: string, glyphCount?: number, };

export type FontInspection = { format: string, outlines: string, variable: boolean, tables: Array<FontTableInfo>, glyphCount?: number, family?: string, style?: string, license?: string, metadataBytes?: number, privateBytes?: number, members?: number, memberFonts?: Array<FontMemberInfo>, };

export type DocxInspection = { sections: number, paragraphs: number, runs: number, headings: number, tables: number, images: number, hyperlinks: number, headerParagraphs: number, footerParagraphs: number, characters: number, textPreview: string, diagnostics: Array<Diagnostic>, };

export type PdfTablePreview = { name: string, page: number, rows: number, columns: number, confidence: string, firstRows: Array<Array<string>>, };

export type PdfInspection = { pages: number, positionedText: number, tables: number, images: number, imageFallbackPages: number, textPreview: string, diagnostics: Array<Diagnostic>, pdfTables?: Array<PdfTablePreview>, };

export type UnsupportedObjectCount = { kind: string, count: number, slides: Array<number>, };

export type PresentationInspection = { slides: number, slideWidthEmu: number | null, slideHeightEmu: number | null, hiddenSlides: Array<number>, slidesWithNotes: Array<number>, masters: number, layouts: number, themes: number, shapes: number, pictures: number, tables: number, groups: number, paragraphs: number, rightToLeftParagraphs: number, characters: number, fonts: Array<string>, unsupported: Array<UnsupportedObjectCount>, textPreview: string, diagnostics: Array<Diagnostic>, };

export type DiagnosticCode = "unsupported-content" | "external-resource" | "missing-backend" | "unsafe-content" | "fidelity-loss";

export type DiagnosticSeverity = "warning" | "error";

export type DiagnosticAction = "normalized" | "omitted" | "substituted" | "flattened" | "rasterized" | "refused";

export type FidelityImpact = "none" | "minor" | "partial-content" | "non-editable-fallback" | "refused";

export type DiagnosticLocation = { packagePart: string | null, page: number | null, slide: number | null, object: string | null, };

export type ReasonParam = number | string;

export type DiagnosticReason = { id: string, params: { [key in string]: ReasonParam }, };

export type Diagnostic = { code: DiagnosticCode, severity: DiagnosticSeverity, location: DiagnosticLocation, construct: string, action: DiagnosticAction, fidelityImpact: FidelityImpact, message: string, reason?: DiagnosticReason, };

export type ModelInspection = { triangles: number, vertices: number, objects: number, groups: number, materials: number, hasNormals: boolean, hasTextureCoordinates: boolean, hasVertexColours: boolean, materialLibrary?: string, polygonsTriangulated: number, };

export type Inspection = { format: InputFormat, family: Family, columns: Array<ColumnInfo>, rowCount: number | null, sample: Array<Array<string | null>>, sheetNames: Array<string>, inspectedSheet?: string | null, looksNonTabular: boolean, suggestedDelimiter: string | null, notes: Array<string>, statsScope: StatsScope, image: ImageInspection | null, document: DocxInspection | null, pdf: PdfInspection | null, audio?: AudioInspection, subtitle?: SubtitleInspection, archive?: ArchiveInspection, video?: VideoInspection, font?: FontInspection, presentation?: PresentationInspection, model?: ModelInspection, };

export type NoteKind = "jsonWrapper" | "typeRecovery" | "multiFrame" | "frameChosen" | "sheetChosen" | "emptySheetsSkipped" | "transparencyFlattened" | "colorProfileDropped" | "emptyObjects" | "nonTabular" | "suggestedDelimiter" | "documentScope" | "uncalculatedFormulas" | "typeNormalized" | "serialDatesKept" | "nonFiniteEmptied" | "nonFiniteAsText" | "integerPrecision" | "decimalPrecision" | "timestampPrecision" | "emptyStringsAsNull" | "blankHeaderRenamed" | "emptyTableColumnsNotStored" | "missingMarkersAsText" | "declaredTypeFallback" | "deletedRecordsSkipped" | "statisticalFileReport" | "embeddedBinaryNotCarried" | "audioResampled" | "audioChannelsDuplicated" | "audioChannelsMixed" | "audioBitDepthReduced" | "audioTagsDropped" | "audioGenerationLoss" | "audioLossyEncode" | "captionConstructsDropped" | "captionTimingKept" | "svgFeaturesIgnored" | "colorModeConverted" | "missingGlyphs" | "svgRasterisedInPlace" | "archiveSpecialDropped" | "archiveHardlinksCopied" | "archiveTimesRounded" | "archiveTimesClamped" | "archiveModesDropped" | "archiveOwnersDropped" | "archiveXattrsDropped" | "archiveWindowsNames" | "archiveCaseCollisions" | "archiveGzipMembers" | "archiveIsoNames" | "videoStreamsDropped" | "videoChaptersDropped" | "videoMetadataDropped" | "videoBrandFound" | "captionTimesRounded" | "pdfTablesDetected" | "pdfTablesLowConfidence" | "captionTextEmpty" | "slideObjectsUnsupported" | "slideContentNotDrawn" | "slideFontsSubstituted" | "hiddenSlidesIncluded" | "geodataReport" | "geodataDropped" | "slideChosen" | "comicEntriesIgnored" | "rawPreviewOnly" | "rawPreviewColourUntagged" | "fontBlocksDropped" | "fontMemberChosen" | "pdfGraphicsNotReproduced" | "pdfSlidesPositioned" | "videoStreamDamage" | "audioFramesSkipped" | "videoAudioCopied" | "videoAudioReencoded" | "gifBytesSkipped" | "sparseColumns" | "modelFeaturesDropped" | "modelRepresentationChanged" | "timestampZoneDropped" | "detectedEncoding" | "archiveDataAfterEnd" | "audioEndMissing" | "titleLineAsHeader" | "numbersAsText" | "calendarPartsDropped" | "valueDetailLost" | "archiveUdfNotRead" | "jsonListsLeftOut" | "jsonMembersLeftOut" | "addonNote" | "addonLoss" | "labelsLeftOut" | "cameraDataNotCarried" | "captionTextAsMarkup" | "audioSpeakersMoved" | "contentLeftOut";

export type NoteDetail = { kind: NoteKind, key: string | null, columns: Array<string>, count: number | null, };

export type PreviewBlockKind = "heading" | "paragraph" | "listItem" | "quote" | "code" | "tableRow" | "imagePage" | "image";

export type PreviewBlock = { kind: PreviewBlockKind, level: number | null, page: number | null, text: string, };

export type ReadingSource = "chosen" | "declared" | "detected" | "default";

export type ReadingChoice = { value: string, name: string, line: string, };

export type TextReading = { delimiter: string | null, delimiterSource: ReadingSource, encoding: string, encodingSource: ReadingSource, encodingChoices?: Array<ReadingChoice>, };

export type DesktopInspection = { fileBytes: number | null, noteDetails: Array<NoteDetail>, previewBlocks: Array<PreviewBlock>, previewTruncated?: boolean, skippedEmptySheet?: string | null, textReading?: TextReading | null, format: InputFormat, family: Family, columns: Array<ColumnInfo>, rowCount: number | null, sample: Array<Array<string | null>>, sheetNames: Array<string>, inspectedSheet?: string | null, looksNonTabular: boolean, suggestedDelimiter: string | null, notes: Array<string>, statsScope: StatsScope, image: ImageInspection | null, document: DocxInspection | null, pdf: PdfInspection | null, audio?: AudioInspection, subtitle?: SubtitleInspection, archive?: ArchiveInspection, video?: VideoInspection, font?: FontInspection, presentation?: PresentationInspection, model?: ModelInspection, };

export type PdfToDocxStage = "reading" | "reflowing" | "writing" | "complete";

export type PdfToDocxFidelity = "reflowed-editable";

export type DocumentConversionFidelity = "markdown-semantic-editable" | "html-semantic-readable" | "epub-semantic-readable" | "plain-text-flattened" | "reflowed-editable" | "image-pages" | "table-pages" | "slide-pages" | "positioned-slides" | "vector-pages" | "vector-and-image-pages";

export type DocumentConversionReport = { pages: number | null, fallbackPages: number, fidelity: DocumentConversionFidelity, diagnostics: Array<Diagnostic>, };

export type CheckLevel = "counts" | "values" | "sample-exact" | "structural";

export type ConvertOutcome = { rows: number, inputBytes: number, outputBytes: number, outputPath: string, document?: DocumentConversionReport | null, notes?: Array<string>, noteDetails?: Array<NoteDetail>, verification?: CheckLevel | null, durationMs: number, replaced?: boolean, };

export type ProgressStage = "checking" | PdfToDocxStage;

export type ProgressPayload = { operationId: string, rows: number, percent: number | null, stage?: ProgressStage | null, completedPages?: number | null, totalPages?: number | null, };

export type BatchFileOutcome = { index: number, input: string, ok: boolean, skipped?: boolean, replaced?: boolean, outputPath?: string | null, document?: DocumentConversionReport | null, notes?: Array<string>, noteDetails?: Array<NoteDetail>, inputBytes?: number | null, outputBytes?: number | null, verification?: CheckLevel | null, durationMs?: number | null, error?: AppError | null, };

export type PlanFileStarted = { operationId: string, index: number, };

export type AppError = { kind: string, message: string, fields: { [key in string]: string }, };

export type LaunchResult = { input: string, outcome: ConvertOutcome | null, error: AppError | null, };

export type DialectArgs = { encoding?: string, delimiter: string | null, quote: string | null, escape: string | null, comment: string | null, fixedWidths: string | null, noHeader: boolean, allStrings: boolean, };

export type ImageArgs = { quality: number | null, lossless: boolean, stripMetadata: boolean, pngPreset?: string, svgSize?: string, };

export type PdfArgs = { pageSize: string | null, marginMm: number | null, orientation: string | null, repeatHeader: boolean | null, allFrames: boolean, allSheets: boolean, };

export type PdfPageEstimate = { pages: number, maxPages: number, };

export type PdfPagePlacement = { frame: number, sourceWidthPx: number, sourceHeightPx: number, pageWidthPt: number, pageHeightPt: number, imageXPt: number, imageYPt: number, imageWidthPt: number, imageHeightPt: number, marginPt: number, scale: number, };

export type PdfPagePlan = { pages: Array<PdfPagePlacement>, totalPages: number, truncated?: boolean, };

export type AudioArgs = { sampleRate: number | null, channels: number | null, flacLevel: number | null, quality: string | null, auEncoding: string | null, };

export type VideoArgs = { videoStream: number | null, audioStream: number | null, };

export type PlannedStream = { index: number, kind: string, codec: string, };

export type VideoPlanWarning = { code: string, bytes: number | null, available: number | null, };

export type VideoPlan = { outcome: string, target: string, tier: string | null, copies: Array<PlannedStream>, leftOut: Array<PlannedStream>, chapters: number, metadata: number, refusal: AppError | null, warnings: Array<VideoPlanWarning>, };

export type DelimitedOutputArgs = { delimiter: string | null, header: boolean | null, lineEnding: string | null, };

export type Verification = "counts" | "values";

export type ReadAs = "text" | "int64" | "float64" | "boolean" | "date32" | "timestamp";

export type ColumnTypeArg = { name: string, readAs: ReadAs, };

export type ExistingRule = "number" | "replace";

export type SavingArgs = { folder?: string, onExisting?: ExistingRule, keep?: Array<string>, };

export type PlannedOutput = { path: string, replaces: boolean, renamed: boolean, };

export type PlanMode = "files" | "sheets" | "frames" | "slides" | "members" | "combined";

export type FileSkip = { "kind": "unsupported", name: string, reason: string, } | { "kind": "unknown-extension" } | { "kind": "no-extension" } | { "kind": "not-a-regular-file" } | { "kind": "unreadable-folder", message: string, };

export type PlannedFile = { path: string, rel: string, bytes: number, format?: InputFormat, family?: Family, skip?: FileSkip, };

export type FolderPlan = { root?: string, files: Array<PlannedFile>, truncated?: number, };

export type PathKind = "file" | "folder";

export type PlanItem = { input: string, to: string, };

export type MirrorArgs = { root: string, };

export type SplitArg = { "by": "rows" } | { "by": "column", column: string, };

export type ConvertExtras = { failOnLoss?: boolean, verification?: Verification, slideDpi?: number, archiveLevel?: number, columnTypes?: Array<ColumnTypeArg>, saving?: SavingArgs, split?: SplitArg, };

export type PlannedSheet = { name: string, rows: number, followOn: boolean, };

export type SplitPlan = { rows: number | null, values: number | null, sheetLimit: number, tooManySheets: boolean, sheets: Array<PlannedSheet>, };

export type InstallKind = "windows-installer" | "windows-zip" | "microsoft-store" | "deb" | "other";

export type AppInfo = { version: string, releaseDate?: string, commit?: string, arch: string, platform: string, installKind: InstallKind, distribution?: string, publisher?: string, cliInstalled: boolean, updatePageUrl?: string, };

export type HistoryStatus = "done" | "failed" | "stopped";

export type HistoryError = { kind: string, message: string, fields?: { [key in string]: string }, };

export type HistoryEntry = { id: string, name: string, inputs: Array<string>, inputCount: number, outputs: Array<string>, outputCount: number, failedCount: number, from: string, to: string, status: HistoryStatus, startedAt: number, finishedAt: number, durationMs: number, inputBytes: number | null, outputBytes: number | null, error: HistoryError | null, options: { [key in string]: string }, verification: CheckLevel | null, };

export type FinderMenuState = "installed" | "absent" | "moveToApplications" | "otherMenuExists" | "unavailable";

export type FinderMenu = { enabled: boolean, state: FinderMenuState, };

