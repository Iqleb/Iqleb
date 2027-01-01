import type { AppError, ErrorKind } from "./ipc.generated";
import { LANGUAGES, MESSAGES, type TKey } from "./locales";
import { isDelimitedPath, knownUnsupported, needsFixedWidths } from "./formats";
import type { UnsupportedReason } from "./formats.generated";
import { displayName, NAME_PARAMS } from "./names";
import { formatNumber } from "./numbers";
import { platform } from "./currentPlatform";

export { loadMessages, MESSAGES, type TKey } from "./locales";

export type Lang = string;

export const LANGS: { code: Lang; label: string }[] = Object.entries(LANGUAGES).map(([code, { label }]) => ({ code, label }));

export function isRtl(lang: Lang): boolean {
  return LANGUAGES[lang].dir === "rtl";
}

export function isLang(value: unknown): value is Lang {
  return typeof value === "string" && Object.hasOwn(LANGUAGES, value);
}

const ERROR_TITLE_KEYS: Record<string, TKey> = {
  io: "errorIo",
  "unsupported-input": "errorUnsupportedInput",
  "non-unicode-name": "errorNonUnicodeName",
  "input-is-folder": "errorInputIsFolder",
  "unsupported-conversion": "errorUnsupportedConversion",
  "duplicate-column": "errorDuplicateColumn",
  "empty-input": "errorEmptyInput",
  "invalid-data": "errorInvalidData",
  "sheet-not-found": "errorSheetNotFound",
  "sheet-index-out-of-range": "errorSheetNotFound",
  "table-not-found": "errorTableNotFound",
  "table-index-out-of-range": "errorTableNotFound",
  "excel-row-limit": "errorExcelRowLimit",
  "excel-date-out-of-range": "errorExcelDateOutOfRange",
  "excel-column-limit": "errorExcelColumnLimit",
  "json-field-limit": "errorJsonFieldLimit",
  "json-schema-limit": "errorJsonSchemaLimit",
  "json-record-limit": "errorJsonRecordLimit",
  "excel-cell-length": "errorExcelCellLength",
  "unsupported-parquet-column": "errorUnsupportedParquetColumn",
  "unsupported-arrow-column": "errorUnsupportedArrowColumn",
  "schema-too-deep": "errorSchemaTooDeep",
  "value-out-of-range": "errorValueOutOfRange",
  "temporal-out-of-range": "errorTemporalOutOfRange",
  "map-key-collision": "errorMapKeyCollision",
  "document-refused": "errorDocumentRefused",
  cancelled: "errorCancelled",
  "read-failed": "errorReadFailed",
  "write-failed": "errorWriteFailed",
  "invalid-row-group-size": "errorInvalidRowGroupSize",
  "invalid-zstd-level": "errorInvalidZstdLevel",
  "unknown-codec": "errorUnknownCodec",
  "needs-memory": "errorNeedsMemory",
  "frame-index-out-of-range": "errorFrameIndexOutOfRange",
  "invalid-page-selector": "errorInvalidPageSelector",
  "no-lossless-mode": "errorNoLosslessMode",
  "invalid-delimiter": "errorInvalidDelimiter",
  "invalid-dialect-marker": "errorInvalidDialectMarker",
  "invalid-fixed-widths": "errorInvalidFixedWidths",
  "invalid-csv-dialect": "errorInvalidCsvDialect",
  "output-is-input": "errorOutputIsInput",
  "unsupported-compressed-output": "errorUnsupportedCompressedOutput",
  "unsupported-compressed-input": "errorUnsupportedCompressedInput",
  "missing-addon": "errorMissingAddon",
  "addon-disabled": "errorAddonNotReady",
  "addon-changed": "errorAddonNotReady",
  "addon-incompatible": "errorAddonNotReady",
  "addon-crashed": "errorAddonFailed",
  "addon-timeout": "errorAddonFailed",
  "addon-protocol": "errorAddonFailed",
  "addon-output-rejected": "errorAddonOutputRejected",
  "program-missing": "errorAddonProgramMissing",
  "sandbox-unavailable": "errorAddonSandboxUnavailable",
  "addon-refused": "errorAddonFailed",
  "decompression-bomb": "errorDecompressionBomb",
  "fanout-truncated": "errorFanoutTruncated",
  "fanout-over-ceiling": "errorFanoutOverCeiling",
  "output-reservation-failed": "errorOutputReservationFailed",
  "output-name-exhausted": "errorOutputNameExhausted",
  "output-folder-missing": "errorOutputFolderMissing",
  "outside-source-folder": "errorOutsideSourceFolder",
  "outside-output-folder": "errorOutsideOutputFolder",
  "inside-output-folder": "errorInsideOutputFolder",
  "output-folder-not-a-folder": "errorOutputFolderNotAFolder",
  "output-folder-read-only": "errorOutputFolderReadOnly",
  "slide-rolled-back": "errorSlideRolledBack",
  "member-rolled-back": "errorMemberRolledBack",
  "output-missing": "errorOutputMissing",
  "source-missing": "errorSourceMissing",
  "no-file-manager": "errorNoFileManager",
  "no-application": "errorNoApplication",
  "app-file-locked": "errorAppFileLocked",
  "app-file-failed": "errorAppFileFailed",
  "open-failed": "errorOpenFailed",
  "workbook-path-too-long": "errorOpenFailed",
  "reveal-failed": "errorRevealFailed",
  "invalid-svg-size": "errorInvalidSvgSize",
  "audio-refused": "errorAudioRefused",
  "archive-refused": "errorArchiveRefused",
  "video-refused": "errorVideoRefused",
  "font-refused": "errorFontRefused",
  "model-refused": "errorModelRefused",
  "fidelity-loss": "errorFidelityLoss",
  internal: "errorInternal",
  forbidden: "errorInternal",
  "invalid-operation": "errorInternal",
  "operation-in-progress": "errorInternal",
  "conversion-running": "errorInternal",
  "invalid-image-quality": "errorInternal",
  "invalid-png-preset": "errorInternal",
  "not-yet-supported": "errorInternal",
  "invalid-line-ending": "errorInternal",
  "invalid-output-delimiter": "errorInternal",
  "unsupported-output-delimiter": "errorInternal",
  "verify-image-mismatch": "errorVerifyImageMismatch",
  "verify-mismatch": "errorVerifyMismatch",
  "verify-read-failed": "errorVerifyReadFailed",
  "unsupported-streaming-output": "errorInternal",
} satisfies Record<ErrorKind, TKey>;

export type Translator = ((key: TKey, params?: Record<string, string | number>) => string) & { lang: Lang };

function placeholders(template: string): string[] {
  return [...template.matchAll(/\{(\w+)\}/g)].map((m) => m[1]);
}

export function interpolate(
  text: string,
  params?: Record<string, string | number>,
): string {
  if (!params) return text;
  return text.replace(/\{(\w+)\}/g, (whole, name: string) =>
    name in params ? String(params[name]) : whole,
  );
}

const PLURAL_FORM = /^(zero|one|two|few|many|other) ([^]*)$/;

export function pluralForms(text: string): Map<string, string> | null {
  if (!text.includes("|") && !text.startsWith("other ")) return null;
  const forms = text.split("|").map((form) => PLURAL_FORM.exec(form));
  if (forms.some((form) => form === null)) return null;
  return new Map(forms.map((form) => [form![1], form![2]]));
}

function pluralForm(rules: Intl.PluralRules, text: string, count: number): string {
  const forms = pluralForms(text);
  return forms ? (forms.get(rules.select(count)) ?? forms.get("other") ?? text) : text;
}

export function makeTranslator(lang: Lang): Translator {
  const table = MESSAGES[lang] ?? MESSAGES.en;
  const rules = new Intl.PluralRules(lang);
  const translate = (key: TKey, rawParams?: Record<string, string | number>) => {
    const text = table[key] ?? MESSAGES.en[key] ?? String(key);
    const count = rawParams?.count;
    const params = rawParams && Object.fromEntries(
      Object.entries(rawParams).map(([name, value]) => [name, typeof value === "number" ? formatNumber(lang, value) : value]),
    );
    return interpolate(typeof count === "number" ? pluralForm(rules, text, count) : text, params);
  };
  return Object.assign(translate, { lang });
}

export function capitalized(text: string, lang: Lang): string {
  return text.charAt(0).toLocaleUpperCase(lang) + text.slice(1);
}

export function isCancellation(error: { kind: string; fields?: Record<string, string> }): boolean {
  return error.kind === "cancelled" || (error.kind === "document-refused" && error.fields?.code === "cancelled");
}

export const REASON_KEYS = {
  patent: "refusalPatent",
  "no-specification": "refusalNoSpecification",
  "no-qualifying-engine": "refusalNoEngine",
  "would-edit-content": "refusalWouldEdit",
} as const satisfies Record<UnsupportedReason, TKey>;

const refusedType = (kind: string, fields: Record<string, string>) =>
  kind === "unsupported-input" ? knownUnsupported(fields.name ?? "") : null;

export function errorTitle(t: Translator, kind: string, fields: Record<string, string> = {}): string {
  const refused = refusedType(kind, fields);
  if (refused) return t("refusalTitle", { format: refused.name });
  if (kind === "missing-addon" && platform() === "macos") return t("refusalTitle", { format: fields.format });
  if (kind === "excel-cell-length" && fields.row === "0") return t("errorExcelColumnNameLength");
  if (kind === "document-refused" && fields.code === "encrypted") return t("errorDocumentEncrypted");
  return t(ERROR_TITLE_KEYS[kind] ?? "errorInternal");
}

export function toAppError(value: unknown): AppError {
  const record = typeof value === "object" && value !== null ? (value as Partial<AppError>) : {};
  const message = typeof value === "string" ? value : typeof record.message === "string" ? record.message : "";
  if (typeof record.kind !== "string") return { kind: "internal", message, fields: {} };
  return { kind: record.kind, message, fields: record.fields ?? {} };
}

type LocalizableError = {
  kind: string;
  message: string;
  fields?: Record<string, string>;
};

const ERROR_BODY_KEYS: Record<string, TKey> = {
  "verify-mismatch": "errorBodyVerifyMismatch",
  "verify-read-failed": "errorBodyVerifyReadFailed",
  "verify-image-mismatch": "errorBodyVerifyImageMismatch",
  "fidelity-loss": "errorBodyFidelityLoss",
  io: "errorBodyIo",
  "unsupported-input": "unsupportedInput",
  "non-unicode-name": "errorBodyNonUnicodeName",
  "input-is-folder": "errorBodyInputIsFolder",
  "duplicate-column": "errorBodyDuplicateColumn",
  "invalid-page-selector": "errorBodyInvalidPageSelector",
  "output-is-input": "errorBodyOutputIsInput",
  "unsupported-compressed-output": "errorBodyUnsupportedCompressedOutput",
  "unsupported-compressed-input": "errorBodyUnsupportedCompressedInput",
  "missing-addon": "errorBodyMissingAddon",
  "addon-disabled": "errorBodyAddonDisabled",
  "addon-changed": "errorBodyAddonChanged",
  "addon-incompatible": "errorBodyAddonIncompatible",
  "addon-crashed": "errorBodyAddonCrashed",
  "addon-timeout": "errorBodyAddonTimeout",
  "addon-protocol": "errorBodyAddonProtocol",
  "addon-output-rejected": "errorBodyAddonOutputRejected",
  "program-missing": "errorBodyProgramMissing",
  "sandbox-unavailable": "errorBodySandboxUnavailable",
  "addon-refused": "errorBodyAddonRefused",
  "empty-input": "errorBodyEmptyInput",
  "invalid-data": "errorBodyInvalidData",
  "sheet-not-found": "errorBodySheetNotFound",
  "sheet-index-out-of-range": "errorBodySheetIndexOutOfRange",
  "table-not-found": "errorBodyTableNotFound",
  "table-index-out-of-range": "errorBodyTableIndexOutOfRange",
  "excel-column-limit": "errorBodyExcelColumnLimit",
  "json-field-limit": "errorBodyJsonFieldLimit",
  "json-schema-limit": "errorBodyJsonSchemaLimit",
  "json-record-limit": "errorBodyJsonRecordLimit",
  "excel-cell-length": "errorBodyExcelCellLength",
  "decompression-bomb": "errorBodyDecompressionBomb",
  "needs-memory": "errorBodyNeedsMemory",
  "no-lossless-mode": "errorBodyNoLosslessMode",
  "unsupported-parquet-column": "errorBodyUnsupportedParquetColumn",
  "unsupported-arrow-column": "errorBodyUnsupportedArrowColumn",
  "schema-too-deep": "errorBodySchemaTooDeep",
  "value-out-of-range": "errorBodyValueOutOfRange",
  "temporal-out-of-range": "errorBodyTemporalOutOfRange",
  "map-key-collision": "errorBodyMapKeyCollision",
  cancelled: "errorBodyCancelled",
  "read-failed": "errorBodyReadFailed",
  "write-failed": "errorBodyWriteFailed",
  "invalid-row-group-size": "errorBodyInvalidRowGroupSize",
  "invalid-zstd-level": "errorBodyInvalidZstdLevel",
  "unknown-codec": "errorBodyUnknownCodec",
  "invalid-delimiter": "errorBodyInvalidDelimiter",
  "invalid-dialect-marker": "errorBodyInvalidDialectMarker",
  "output-reservation-failed": "errorBodyOutputReservationFailed",
  "output-name-exhausted": "errorBodyOutputNameExhausted",
  "output-folder-missing": "errorBodyOutputFolderMissing",
  "outside-source-folder": "errorBodyOutsideSourceFolder",
  "outside-output-folder": "errorBodyOutsideOutputFolder",
  "inside-output-folder": "errorBodyInsideOutputFolder",
  "output-folder-not-a-folder": "errorBodyOutputFolderNotAFolder",
  "output-folder-read-only": "errorBodyOutputFolderReadOnly",
  "slide-rolled-back": "errorBodySlideRolledBack",
  "member-rolled-back": "errorBodyMemberRolledBack",
  "output-missing": "errorBodyOutputMissing",
  "source-missing": "errorBodySourceMissing",
  "no-file-manager": "errorBodyNoFileManager",
  "no-application": "errorBodyNoApplication",
  "app-file-locked": "errorBodyAppFileLocked",
  "app-file-failed": "errorBodyAppFileFailed",
  "open-failed": "errorBodyOpenFailed",
  "workbook-path-too-long": "errorBodyWorkbookPathTooLong",
  "reveal-failed": "errorBodyRevealFailed",
  "invalid-svg-size": "svgSizeHint",
} satisfies Partial<Record<ErrorKind, TKey>>;

const ERROR_DETAIL_KEYS: Record<string, TKey> = {
  "quality-range": "errorDetailQualityRange",
  "json-array-of-objects": "errorDetailJsonArrayOfObjects",
  "sqlite-database": "errorDetailSqliteDatabase",
  "excel-writable-spreadsheet": "errorDetailExcelWritableSpreadsheet",
  "tabular-data": "errorDetailTabularData",
  "object-or-array-of-objects": "errorDetailObjectOrArrayOfObjects",
  "no-header-row": "errorDetailNoHeaderRow",
  "sheet-is-empty": "errorDetailSheetIsEmpty",
  "sheet-is-chart": "errorDetailSheetIsChart",
  "sheet-is-dialog": "errorDetailSheetIsDialog",
  "sheet-is-macro": "errorDetailSheetIsMacro",
  "no-sheet-holds-cells": "errorDetailNoSheetHoldsCells",
  "json-array-has-no-records": "errorDetailJsonArrayHasNoRecords",
  "no-json-lines": "errorDetailNoJsonLines",
  "table-has-no-columns": "errorDetailTableHasNoColumns",
  "quality-given": "errorDetailQualityGiven",
  "dimension-outside-grid": "errorDetailDimensionOutsideGrid",
  "dimension-reversed": "errorDetailDimensionReversed",
  "ods-cell-outside-grid": "errorDetailOdsCellOutsideGrid",
  "json-record-not-object": "errorDetailJsonRecordNotObject",
  "jsonl-line-not-object": "errorDetailJsonlLineNotObject",
  "jsonl-line-not-json": "errorDetailJsonlLineNotJson",
  "looks-like-json-lines": "errorDetailLooksLikeJsonLines",
  "sqlite-header-missing": "errorDetailSqliteHeaderMissing",
  "sqlite-file-ends-before-header-size": "errorDetailSqliteFileEndsBeforeHeaderSize",
  "sqlite-database-damaged": "errorDetailSqliteDatabaseDamaged",
  "sqlite-path-not-unicode": "errorDetailSqlitePathNotUnicode",
  "sqlite-path-aliased": "errorDetailSqlitePathAliased",
  "sqlite-hot-journal": "errorDetailSqliteHotJournal",
  "sqlite-wal-needs-writable-folder": "errorDetailSqliteWalNeedsWritableFolder",
  "images-are-not-tabular": "errorDetailImagesAreNotTabular",
  "orc-top-level-not-struct": "errorDetailOrcTopLevelNotStruct",
  "orc-undecodable": "errorDetailOrcUndecodable",
  "orc-codec-unsupported": "errorDetailOrcCodecUnsupported",
  "orc-column-undecodable": "errorDetailOrcColumnUndecodable",
  "excel-undecodable": "errorDetailExcelUndecodable",
  "zip-package-damaged": "errorDetailZipPackageDamaged",
  "parquet-panicked": "errorDetailParquetPanicked",
  "parquet-footer-overruns": "errorDetailParquetFooterOverruns",
  "arrow-ipc-damaged": "errorDetailArrowIpcDamaged",
  "input-variant-unsupported": "errorDetailInputVariantUnsupported",
  "ods-output-too-large": "errorDetailOdsOutputTooLarge",
  "split-too-many-sheets": "errorDetailSplitTooManySheets",
  "split-column-not-found": "errorDetailSplitColumnNotFound",
  "split-pending-rows": "errorDetailSplitPendingRows",
  "sqlite-schema-too-large": "errorDetailSqliteSchemaTooLarge",
  "workbook-damaged": "errorDetailWorkbookDamaged",
  "image-damaged": "errorDetailImageDamaged",
  "image-refused": "errorDetailImageRefused",
  "not-read-as-table": "errorDetailNotReadAsTable",
  "csv-option-refused": "errorDetailCsvOptionRefused",
  "people-refused": "errorDetailPeopleRefused",
  "read-interrupted": "errorDetailReadInterrupted",
  "sqlite-refused": "errorDetailSqliteRefused",
  "resources-held": "errorDetailResourcesHeld",
  "media-refused": "errorDetailMediaRefused",
  "batch-over-budget": "errorDetailBatchOverBudget",
  "csv-parse-refused": "errorDetailCsvParseRefused",
  "xml-records-refused": "errorDetailXmlRecordsRefused",
  "html-tables-refused": "errorDetailHtmlTablesRefused",
  "ods-refused": "errorDetailOdsRefused",
  "workbook-over-limit": "errorDetailWorkbookOverLimit",
  "avro-refused": "errorDetailAvroRefused",
  "read-refused": "errorDetailReadRefused",
  "json-refused": "errorDetailJsonRefused",
  "memory-limit-refused": "errorDetailMemoryLimitRefused",
  "output-refused": "errorDetailOutputRefused",
  "parquet-header-over-budget": "errorDetailParquetHeaderOverBudget",
  "parquet-header-overruns": "errorDetailParquetHeaderOverruns",
  "parquet-data-page-damaged": "errorDetailParquetDataPageDamaged",
  "parquet-footer-damaged": "errorDetailParquetFooterDamaged",
  "parquet-arrow-schema-damaged": "errorDetailParquetArrowSchemaDamaged",
  "parquet-codec-unsupported": "errorDetailParquetCodecUnsupported",
  "parquet-wide-integer": "errorDetailParquetWideInteger",
  "parquet-encoding-unsupported": "errorDetailParquetEncodingUnsupported",
  "parquet-flba-timestamp": "errorDetailParquetFlbaTimestamp",
  "parquet-page-checksum-mismatch": "errorDetailParquetPageChecksumMismatch",
  "parquet-delta-lengths-invalid": "errorDetailParquetDeltaLengthsInvalid",
  "parquet-file-ends-before-footer": "errorDetailParquetFileEndsBeforeFooter",
  "parquet-bit-packed-levels": "errorDetailParquetBitPackedLevels",
  "not-utf8": "errorDetailNotUtf8",
  "not-utf8-delimited": "errorDetailNotUtf8Delimited",
  "invalid-encoded-text": "errorDetailInvalidEncodedText",
  "encoding-conflict": "errorDetailEncodingConflict",
  "avro-allocation-limit": "errorDetailAvroAllocationLimit",
  "avro-value-over-limit": "errorDetailAvroValueOverLimit",
  "avro-data-block-damaged": "errorDetailAvroDataBlockDamaged",
  "avro-header-damaged": "errorDetailAvroHeaderDamaged",
  "avro-schema-damaged": "errorDetailAvroSchemaDamaged",
  "file-ends-early": "errorDetailFileEndsEarly",
  "compressed-data-damaged": "errorDetailCompressedDataDamaged",
  "decoder-memory-limit": "errorDetailDecoderMemoryLimit",
  "memory-requirement": "errorDetailMemoryRequirement",
  "parquet-metadata-limit": "errorDetailParquetMetadataLimit",
  "json-top-level-not-array": "errorDetailJsonTopLevelNotArray",
  "json-top-level-object-has-no-array": "errorDetailJsonTopLevelObjectHasNoArray",
  "json-array-not-closed": "errorDetailJsonArrayNotClosed",
  "json-nested-array-not-closed": "errorDetailJsonNestedArrayNotClosed",
  "json-object-not-closed": "errorDetailJsonObjectNotClosed",
  "json-expected-colon": "errorDetailJsonExpectedColon",
  "json-expected-string-key": "errorDetailJsonExpectedStringKey",
  "json-expected-top-level-object": "errorDetailJsonExpectedTopLevelObject",
  "json-wrapped-key-not-found": "errorDetailJsonWrappedKeyNotFound",
  "json-wrapped-key-not-array": "errorDetailJsonWrappedKeyNotArray",
  "json-invalid-object-key": "errorDetailJsonInvalidObjectKey",
  "json-expected-value": "errorDetailJsonExpectedValue",
  "json-damaged": "errorDetailJsonDamaged",
  "json-nested-too-deep": "errorDetailJsonNestedTooDeep",
  "json-comment": "errorDetailJsonComment",
  "json-cut-short": "errorDetailJsonCutShort",
  "json-maybe-delimited-text": "errorDetailJsonMaybeDelimitedText",
  "excel-sheet-too-big": "errorDetailExcelSheetTooBig",
  "excel-sheet-extent-too-big": "errorDetailExcelSheetExtentTooBig",
  "excel-sheet-dimensions-damaged": "errorDetailExcelSheetDimensionsDamaged",
  "csv-row-field-count": "errorDetailCsvRowFieldCount",
  "csv-title-above-header": "errorDetailCsvTitleAboveHeader",
  "image-header-too-big": "errorDetailImageHeaderTooBig",
  "image-decoder-limits": "errorDetailImageDecoderLimits",
  "image-too-wide": "errorDetailImageTooWide",
  "image-too-tall": "errorDetailImageTooTall",
  "decoded-pixel-buffer-dimensions": "errorDetailDecodedPixelBufferDimensions",
  "json-value-wrong-type": "errorDetailJsonValueWrongType",
  "json-late-key": "errorDetailJsonLateKey",
  "column-text-not-utf8": "errorDetailColumnTextNotUtf8",
  "sqlite-unexpected-class": "errorDetailSqliteUnexpectedClass",
  "sqlite-text-not-utf8": "errorDetailSqliteTextNotUtf8",
  "output-directory-reservation-failed": "errorDetailOutputDirectoryReservationFailed",
  "output-not-regular-file": "errorDetailOutputNotRegularFile",
  "output-open-file-limit": "errorDetailOutputOpenFileLimit",
  "input-open-file-limit": "errorDetailInputOpenFileLimit",
  "output-name-rejected": "errorDetailOutputNameRejected",
  "output-replace-refused": "errorDetailOutputReplaceRefused",
  "parquet-encode-workers-terminated": "errorDetailParquetEncodeWorkersTerminated",
  "lossless-jpeg-is-lossy": "errorDetailLosslessJpegIsLossy",
  "lossless-gif-is-quantized": "errorDetailLosslessGifIsQuantized",
  "lossless-image-color-unsupported": "errorDetailLosslessImageColorUnsupported",
  "lossless-apng-read-at-8-bit": "errorDetailLosslessApngReadAt8Bit",
  "jpeg-variant-unsupported": "errorDetailJpegVariantUnsupported",
  "bmp-variant-unsupported": "errorDetailBmpVariantUnsupported",
  "tiff-page-unsupported": "errorDetailTiffPageUnsupported",
  "image-holds-other-format": "errorDetailImageHoldsOtherFormat",
  "comic-page-holds-other-format": "errorDetailComicPageHoldsOtherFormat",
  "image-chunk-checksum": "errorDetailImageChunkChecksum",
  "pdf-too-many-pages": "errorDetailPdfTooManyPages",
  "pdf-output-too-large": "errorDetailPdfOutputTooLarge",
  "table-pdf-text-limit": "errorDetailTablePdfTextLimit",
  "table-pdf-cell-limit": "errorDetailTablePdfCellLimit",
  "table-pdf-glyph-limit": "errorDetailTablePdfGlyphLimit",
  "table-pdf-row-too-tall": "errorDetailTablePdfRowTooTall",
  "json-too-many-fields": "errorDetailJsonTooManyFields",
  "json-schema-too-large": "errorDetailJsonSchemaTooLarge",
  "json-record-too-large": "errorDetailJsonRecordTooLarge",
  "json-member-too-large": "errorDetailJsonMemberTooLarge",
  "json-key-too-large": "errorDetailJsonKeyTooLarge",
  "nested-cell-too-large": "errorDetailNestedCellTooLarge",
  "excel-date-time-unparseable": "errorDetailExcelDateTimeUnparseable",
  "quoted-field-not-closed": "errorDetailQuotedFieldNotClosed",
  "text-after-closing-quote": "errorDetailTextAfterClosingQuote",
};

const VALUE_TYPE_KEYS: Record<string, TKey> = {
  "json-null": "errorDetailValueJsonNull",
  "json-boolean": "errorDetailValueJsonBoolean",
  "json-number": "errorDetailValueJsonNumber",
  "json-string": "errorDetailValueJsonString",
  "json-array": "errorDetailValueJsonArray",
  "json-object": "errorDetailValueJsonObject",
  integer: "errorDetailValueInteger",
  number: "errorDetailValueNumber",
  boolean: "errorDetailValueBoolean",
  "sqlite-null": "errorDetailValueSqliteNull",
  "sqlite-integer": "errorDetailValueSqliteInteger",
  "sqlite-real": "errorDetailValueSqliteReal",
  "sqlite-text": "errorDetailValueSqliteText",
  "sqlite-blob": "errorDetailValueSqliteBlob",
};

const POSITION_KEYS: Record<string, TKey> = {
  record: "errorDetailPositionRecord",
  line: "errorDetailPositionLine",
};

const TEXT_UNIT_KEYS: Record<string, TKey> = {
  "row-group": "errorTextUnitRowGroup",
  "record-batch": "errorTextUnitRecordBatch",
  stripe: "errorTextUnitStripe",
  row: "errorTextUnitRow",
};

const SHEET_MEASURE_KEYS: Record<string, TKey> = {
  declares: "errorDetailMeasureDeclares",
  spans: "errorDetailMeasureSpans",
};

const PARQUET_STAGE_KEYS: Record<string, TKey> = {
  "footer-preflight": "errorDetailStageFooterPreflight",
  "footer-decode": "errorDetailStageFooterDecode",
  "page-headers": "errorDetailStagePageHeaders",
  "page-data": "errorDetailStagePageData",
};

const TEXT_ENCODING_KEYS: Record<string, TKey> = {
  "utf-16le": "errorDetailEncodingUtf16Le",
  "utf-16be": "errorDetailEncodingUtf16Be",
  "utf-32le": "errorDetailEncodingUtf32Le",
  "utf-32be": "errorDetailEncodingUtf32Be",
  other: "errorDetailEncodingOther",
};

const JSON_COMMENT_KEYS: Record<string, TKey> = {
  block: "errorDetailCommentMarkerBlock",
  line: "errorDetailCommentMarkerLine",
};

const JSON_OPEN_KEYS: Record<string, TKey> = {
  string: "errorDetailJsonOpenString",
  number: "errorDetailJsonOpenNumber",
  word: "errorDetailJsonOpenWord",
  colon: "errorDetailJsonOpenColon",
};

const DETAIL_PARAMETER_KEYS: Record<string, Record<string, Record<string, TKey>>> = {
  "json-record-not-object": { found: VALUE_TYPE_KEYS },
  "jsonl-line-not-object": { found: VALUE_TYPE_KEYS },
  "parquet-panicked": { stage: PARQUET_STAGE_KEYS },
  "excel-sheet-too-big": { measure: SHEET_MEASURE_KEYS },
  "json-value-wrong-type": {
    wanted: VALUE_TYPE_KEYS,
    atKind: POSITION_KEYS,
  },
  "json-late-key": { atKind: POSITION_KEYS },
  "json-comment": { kind: JSON_COMMENT_KEYS },
  "json-cut-short": { open: JSON_OPEN_KEYS },
  "json-too-many-fields": { atKind: POSITION_KEYS },
  "json-schema-too-large": { atKind: POSITION_KEYS },
  "json-record-too-large": { atKind: POSITION_KEYS },
  "not-utf8": { encoding: TEXT_ENCODING_KEYS },
  "sqlite-unexpected-class": { class: VALUE_TYPE_KEYS },
  "column-text-not-utf8": { unit: TEXT_UNIT_KEYS },
};

const EXPECTATION_PHRASES: [RegExp, TKey, (string | string[])?][] = [
  [/^UTF-8 text$/, "errorExpectedUtf8Text"],
  [/^([\w-]+) text$/, "errorExpectedEncodedText", "encoding"],
  [/^a \.(\w+) text file$/, "errorExpectedTextFile", "extension"],
  [/^(\w+)-compressed data$/, "errorExpectedCompressedData", "codec"],
  [/^(\w+) data$/, "errorExpectedCodecData", "codec"],
  [/^an Excel \(\.(\w+)\) workbook$/, "errorExpectedExcelWorkbook", "extension"],
  [/^an OpenDocument \(\.ods\) spreadsheet$/, "errorExpectedOdsSpreadsheet"],
  [/^an Excel or ODS workbook$/, "errorExpectedWorkbook"],
  [/^an Avro object container file$/, "errorExpectedAvroContainer"],
  [/^ORC file$/, "errorExpectedOrcFile"],
  [/^an Esri Shapefile$/, "errorExpectedEsriShapefile"],
  [/^a dBase table$/, "errorExpectedDbaseTable"],
  [/^a Stata data file$/, "errorExpectedStataFile"],
  [/^a SAS transport file$/, "errorExpectedSasTransport"],
  [/^a GeoPackage$/, "errorExpectedGeopackage"],
  [/^camera RAW$/, "errorExpectedCameraRaw"],
  [/^an image at most (.+) px wide and tall to write as (.+)$/, "errorExpectedImageAtMost", ["limit", "format"]],
  [/^an image of a size (\w+) can hold: 1 to (\d+) px wide and 1 to \2 px tall$/, "errorExpectedIcoSize", ["format", "side"]],
  [/^an image of a size (\w+) can hold: (.+) and (\d+×\d+) px$/, "errorExpectedIcnsSize", ["format", "sizes", "last"]],
  [/^images of different sizes for one (.+) file$/, "errorExpectedIconSizesDistinct", "format"],
  [/^PNG preset \('default', 'fast', or 'best'\)$/, "errorExpectedPngPreset"],
  [/^features a (.+) file can hold$/, "errorExpectedFeaturesFile", "format"],
  [/^a (.+) file$/, "errorExpectedFormatFile", "format"],
];

function localizedExpectation(t: Translator, text: string): string {
  for (const [pattern, key, param] of EXPECTATION_PHRASES) {
    const match = pattern.exec(text);
    if (!match) continue;
    if (param === undefined) return t(key);
    const names = typeof param === "string" ? [param] : param;
    return t(key, Object.fromEntries(names.map((name, at) => [name, match[at + 1]])));
  }
  return text;
}

const FOREIGN_DETAIL_PARAMETERS = ["innerMessage"] as const;

const DIALECT_MARKER_KEYS: Record<string, TKey> = {
  delimiter: "delimiter",
  quote: "quote",
  escape: "escape",
  comment: "comment",
};

const FIXED_WIDTHS_REASON_KEYS: Record<string, TKey> = {
  "empty-entry": "errorFixedWidthsReasonEmptyEntry",
  "too-many-columns": "errorFixedWidthsReasonTooManyColumns",
  mixed: "errorFixedWidthsReasonMixed",
  "malformed-pair": "errorFixedWidthsReasonMalformedPair",
  zero: "errorFixedWidthsReasonZero",
  "too-large": "errorFixedWidthsReasonTooLarge",
  "not-a-number": "errorFixedWidthsReasonNotANumber",
  "ends-before-start": "errorFixedWidthsReasonEndsBeforeStart",
  overlaps: "errorFixedWidthsReasonOverlaps",
};

const CSV_DIALECT_BODY_KEYS: Record<string, TKey> = {
  "same-marker": "errorBodyInvalidCsvDialectSameMarker",
  "control-character": "errorBodyInvalidCsvDialectControlCharacter",
};

const FAMILY_KEYS: Record<string, TKey> = {
  tabular: "familyTabular",
  image: "familyImage",
  document: "familyDocument",
  presentation: "familyPresentation",
  audio: "familyAudio",
  video: "familyVideo",
  subtitle: "familySubtitle",
  archive: "familyArchive",
};

const DOCUMENT_REFUSAL_BODY_KEYS: Record<string, TKey> = {
  "unsupported-feature": "errorBodyDocumentRefusedUnsupported",
  "unsupported-content": "errorBodyDocumentRefusedUnsupported",
  malformed: "errorBodyDocumentRefusedInvalid",
  "unsafe-path": "errorBodyDocumentRefusedInvalid",
  "invalid-utf8": "errorBodyDocumentRefusedNotUtf8",
  "invalid-input": "errorBodyDocumentRefusedInvalid",
  "limit-exceeded": "errorBodyDocumentRefusedLimit",
  "unsupported-encoding": "errorBodyDocumentRefusedUnsupported",
  "timed-out": "errorBodyDocumentRefusedTimedOut",
  encrypted: "errorBodyDocumentRefusedEncrypted",
  "no-table-detected": "errorBodyDocumentRefusedNoTable",
  "active-content": "errorBodyDocumentRefusedActiveContent",
  "external-resource": "errorBodyDocumentRefusedExternalResource",
  cancelled: "errorBodyCancelled",
  io: "errorBodyWriteFailed",
};

const PDF_WITHOUT_TEXT_STAGES: readonly string[] = ["reflow", "pdf-text"];

const FANOUT_OVER_CEILING_BODY_KEYS: Record<string, TKey> = {
  frame: "errorBodyFanoutOverCeilingFrame",
  page: "errorBodyFanoutOverCeilingPage",
  sheet: "errorBodyFanoutOverCeilingSheet",
  table: "errorBodyFanoutOverCeilingTable",
  slide: "errorBodyFanoutOverCeilingSlide",
  member: "errorBodyFanoutOverCeilingMember",
};

const COUNTED_BODY_FIELDS: Partial<Record<TKey, string>> = {
  errorBodySheetIndexOutOfRange: "count",
  errorBodyTableIndexOutOfRange: "count",
  errorBodyFanoutTruncated: "total",
  errorBodyFanoutOverCeilingFrame: "count",
  errorBodyFanoutOverCeilingTable: "count",
  errorBodyFanoutOverCeilingSlide: "count",
  errorBodyFanoutOverCeilingMember: "count",
};

const AUDIO_REFUSAL_BODY_KEYS: Record<string, TKey> = {
  "audio-sample-rate": "errorBodyAudioSample",
  "audio-duration-limit": "errorBodyAudioDuration",
  "audio-sample-limit": "errorBodyAudioSampleLimit",
  "audio-channel-limit": "errorBodyAudioChannel",
  "audio-tag-limit": "errorBodyAudioTag",
  "audio-art-limit": "errorBodyAudioArt",
  "audio-output-limit": "errorBodyAudioOutput",
  "audio-needs-memory": "errorBodyAudioMemory",
  "audio-quality-unsupported": "errorBodyAudioQuality",
  "audio-bitrate-range": "errorBodyAudioBitrate",
  "audio-target-sample-rate": "errorBodyAudioTargetRate",
  "audio-target-channels": "errorBodyAudioTargetChannels",
};

const ARCHIVE_REFUSAL_BODY_KEYS: Record<string, TKey> = {
  "archive-name-empty": "errorBodyArchiveNameEmpty",
  "archive-name-length": "errorBodyArchiveNameLength",
  "archive-name-nul": "errorBodyArchiveNameNul",
  "archive-name-absolute": "errorBodyArchiveNameAbsolute",
  "archive-name-drive": "errorBodyArchiveNameDrive",
  "archive-name-parent": "errorBodyArchiveNameParent",
  "archive-name-duplicate": "errorBodyArchiveNameDuplicate",
  "archive-encrypted": "errorBodyArchiveEncrypted",
  "archive-encrypted-headers": "errorBodyArchiveEncryptedHeaders",
  "archive-multi-volume": "errorBodyArchiveMultiVolume",
  "archive-self-extracting": "errorBodyArchiveSelfExtracting",
  "archive-entry-limit": "errorBodyArchiveEntryLimit",
  "archive-total-limit": "errorBodyArchiveTotalLimit",
  "archive-entry-ratio": "errorBodyArchiveEntryRatio",
  "archive-size-mismatch": "errorBodyArchiveSizeMismatch",
  "archive-hardlink-limit": "errorBodyArchiveHardlinkLimit",
  "archive-hardlink-target": "errorBodyArchiveHardlinkTarget",
  "archive-symlink-unsupported": "errorBodyArchiveSymlinkUnsupported",
  "archive-needs-memory": "errorBodyArchiveMemory",
  "archive-disk-space": "errorBodyArchiveDiskSpace",
  "archive-same-format": "errorBodyArchiveSameFormat",
  "archive-level-unsupported": "errorBodyArchiveLevelUnsupported",
  "archive-level-range": "errorBodyArchiveLevelRange",
  "archive-cab-span": "errorBodyArchiveCabSpan",
  "archive-single-entry": "errorBodyArchiveSingleEntry",
  "archive-not-regular-file": "errorBodyArchiveNotRegularFile",
  "archive-no-entries": "errorBodyArchiveNoEntries",
};

const MEDIA_REFUSAL_BODY_KEYS: Record<string, TKey> = {
  "video-duration-limit": "errorBodyVideoTooLong",
  "video-packet-limit": "errorBodyVideoTooLong",
  "video-output-limit": "errorBodyVideoTooLong",
  "video-resolution-limit": "errorBodyVideoTooComplex",
  "video-channel-limit": "errorBodyVideoTooComplex",
  "video-packet-size-limit": "errorBodyVideoTooComplex",
  "video-element-limit": "errorBodyVideoTooComplex",
  "video-nesting-limit": "errorBodyVideoTooComplex",
  "video-stream-limit": "errorBodyVideoTooComplex",
  "video-needs-memory": "errorBodyVideoMemory",
  "video-disk-space": "errorBodyVideoDiskSpace",
  "video-container-unsupported": "errorBodyVideoContainer",
  "video-codec-not-carried": "errorBodyVideoCodec",
  "video-audio-codec-unavailable": "errorBodyVideoAudioUnavailable",
  "video-audio-reencode-unavailable": "errorBodyVideoAudioReencode",
  "video-no-video-stream": "errorBodyVideoNoPicture",
  "video-no-audio-stream": "errorBodyVideoNoSound",
  "video-protected": "errorBodyVideoProtected",
  "video-timestamps": "errorBodyVideoDamaged",
  "video-no-program": "errorBodyVideoDamaged",
  "video-stream-not-found": "errorBodyVideoStream",
  "video-stream-kind-mismatch": "errorBodyVideoStream",
  "font-outline-mismatch": "errorBodyFontFormat",
  "font-input-only": "errorBodyFontFormat",
  "font-collection-members": "errorBodyFontTooLarge",
  "font-collection-bytes": "errorBodyFontTooLarge",
  "font-table-count": "errorBodyFontTooLarge",
  "font-table-bytes": "errorBodyFontTooLarge",
  "font-total-bytes": "errorBodyFontTooLarge",
  "font-block-bytes": "errorBodyFontTooLarge",
  "font-eot-compressed": "errorBodyFontCompressed",
  "font-collection": "errorBodyFontCollection",
  "model-input-bytes": "errorBodyModelTooLarge",
  "model-output-bytes": "errorBodyModelTooLarge",
  "model-vertex-count": "errorBodyModelTooLarge",
  "model-face-count": "errorBodyModelTooLarge",
  "model-line-length": "errorBodyModelTooLarge",
  "model-material-count": "errorBodyModelTooLarge",
  "model-texture-count": "errorBodyModelTooLarge",
  "model-sibling-bytes": "errorBodyModelTooLarge",
  "model-no-faces": "errorBodyModelNoSurface",
  "model-stl-multiple-solids": "errorBodyModelSolids",
  "model-stl-size": "errorBodyModelDamaged",
  "model-ply-count": "errorBodyModelDamaged",
  "model-ply-header": "errorBodyModelDamaged",
  "model-non-finite": "errorBodyModelDamaged",
};

const OUTPUT_FAILURES: readonly string[] = ["output-reservation-failed", "write-failed"];

function macErrorBodyKey(kind: string, fields: Record<string, string>): TKey | null {
  if (kind === "missing-addon") return fields.format === "HEIC" ? "errorBodyMissingAddonMacHeic" : "errorBodyMissingAddonMac";
  if (kind === "no-application") return "errorBodyMacNoApplication";
  const notPermitted = OUTPUT_FAILURES.includes(kind) && fields.detail?.includes("(os error 1)");
  return notPermitted && fields.detailTag !== "output-replace-refused" ? "errorBodyMacNotPermitted" : null;
}

function errorBodyKey(kind: string, fields: Record<string, string>): TKey | null {
  const mac = platform() === "macos" ? macErrorBodyKey(kind, fields) : null;
  if (mac) return mac;
  if (kind === "unsupported-conversion") {
    if (fields.reason === "same-family") return "errorBodyUnsupportedConversionSame";
    if (fields.reason === "unsupported-pair") return "errorBodyUnsupportedConversionPair";
    return fields.reason === "cross-family" ? "errorBodyUnsupportedConversionCross" : null;
  }
  if (
    kind === "needs-memory" &&
    (fields.detailTag === "image-too-wide" || fields.detailTag === "image-too-tall")
  ) {
    return "errorBodyImageAxisLimit";
  }
  if (kind === "needs-memory" && fields.detailTag === "excel-sheet-extent-too-big") {
    return "errorBodyExcelExtentLimit";
  }
  if (kind === "excel-date-out-of-range") {
    return (fields.value ?? "").startsWith("1899-12-31T")
      ? "errorBodyExcelDateOutOfRangeTimeOfDay"
      : "errorBodyExcelDateOutOfRange";
  }
  if (kind === "excel-cell-length" && fields.row === "0") {
    return "errorBodyExcelColumnNameLength";
  }
  if (kind === "excel-cell-length" && "line" in fields) {
    return "errorBodyExcelCellLengthLine";
  }
  if (kind === "duplicate-column" && "format" in fields) {
    return "errorBodyDuplicateColumnSchema";
  }
  if (kind === "excel-row-limit") {
    return fields.atLeast === "true"
      ? "errorBodyExcelRowLimitAtLeast"
      : "errorBodyExcelRowLimit";
  }
  if (kind === "fanout-truncated") {
    return "errorBodyFanoutTruncated";
  }
  if (kind === "fanout-over-ceiling") {
    return FANOUT_OVER_CEILING_BODY_KEYS[fields.unit] ?? null;
  }
  if (kind === "invalid-csv-dialect") {
    return CSV_DIALECT_BODY_KEYS[fields.reason] ?? null;
  }
  if (kind === "invalid-fixed-widths") {
    if (fields.reason === "with-markers") return "errorBodyFixedWidthsWithMarkers";
    return fields.reason in FIXED_WIDTHS_REASON_KEYS ? "errorBodyInvalidFixedWidths" : null;
  }
  if (kind === "audio-refused") {
    return AUDIO_REFUSAL_BODY_KEYS[fields.refusal] ?? null;
  }
  if (kind === "archive-refused") {
    if (fields.refusal === "archive-size-mismatch" && Number(fields.actual) > Number(fields.declared)) return "errorBodyArchiveSizeMismatchMore";
    return ARCHIVE_REFUSAL_BODY_KEYS[fields.refusal] ?? null;
  }
  if (kind === "video-refused" || kind === "font-refused" || kind === "model-refused") {
    return MEDIA_REFUSAL_BODY_KEYS[fields.refusal] ?? null;
  }
  if (kind === "document-refused") {
    if (fields.code === "unsupported-content" && PDF_WITHOUT_TEXT_STAGES.includes(fields.stage)) return "errorBodyDocumentRefusedNoText";
    return DOCUMENT_REFUSAL_BODY_KEYS[fields.code] ?? "errorBodyDocumentRefused";
  }
  if (kind === "frame-index-out-of-range") {
    if (fields.unit === "frame") {
      return fields.count === "1"
        ? "errorBodyFrameIndexOutOfRangeOne"
        : "errorBodyFrameIndexOutOfRange";
    }
    if (fields.unit === "page") {
      return fields.count === "1"
        ? "errorBodyPageIndexOutOfRangeOne"
        : "errorBodyPageIndexOutOfRange";
    }
    return null;
  }
  return ERROR_BODY_KEYS[kind] ?? null;
}

const DECODER_ADVICE: Record<string, string> = {
  xz: "xz --lzma2=dict=64MiB",
  lzma: "xz --format=lzma --lzma1=dict=64MiB",
  zstd: "zstd --long=27",
};

function isUtf16Delimited(fields: Record<string, string>): boolean {
  const path = fields.path ?? "";
  return /^utf-16/.test(fields.encoding ?? "") && (isDelimitedPath(path) || needsFixedWidths(path));
}

function localizedDetail(
  t: Translator,
  tag: string,
  text: string,
  fields: Record<string, string>,
): string | null {
  if (tag === "name") return localizedExpectation(t, text);
  if (tag === "foreign" || tag === "document-refused") return t("errorForeignQuote", { text });

  const baseKey = ERROR_DETAIL_KEYS[tag];
  if (baseKey === undefined) return null;
  const key =
    tag === "not-utf8" && isUtf16Delimited(fields)
      ? "errorDetailNotUtf8Utf16Delimited"
      : tag === "not-utf8" && !("byte" in fields)
      ? "errorDetailNotUtf8NoByte"
      : tag === "not-utf8-delimited" && fields.legacy === "non-latin"
      ? "errorDetailNotUtf8DelimitedNonLatin"
      : tag === "not-utf8-delimited" && fields.legacy === "double-byte"
      ? "errorDetailNotUtf8DelimitedDoubleByte"
      : tag === "not-utf8-delimited" && !("byte" in fields)
      ? "errorDetailNotUtf8DelimitedNoByte"
      : tag === "output-replace-refused" && platform() !== "windows"
      ? "errorDetailOutputReplaceRefusedLinux"
      : tag === "sheet-is-empty" && "errorsOnly" in fields
      ? "errorDetailSheetHoldsOnlyErrors"
      : tag === "json-late-key" && !("atKind" in fields)
      ? "errorDetailJsonLateKeyNoPlace"
      : tag === "split-column-not-found" && "closest" in fields
      ? "errorDetailSplitColumnNotFoundClosest"
      : tag === "memory-requirement" && !("requiredMib" in fields)
      ? "errorDetailMemoryRequirementOverLimit"
      : tag === "memory-requirement" && "suggestMib" in fields
      ? "errorDetailMemoryRequirementAdvice"
      : tag === "parquet-metadata-limit" && "suggestMib" in fields
      ? "errorDetailParquetMetadataLimitAdvice"
      : tag === "column-text-not-utf8" && !("unit" in fields)
      ? "errorDetailColumnTextNotUtf8NoPlace"
      : tag === "sqlite-text-not-utf8" && "row" in fields
        ? "errorDetailSqliteTextNotUtf8Row"
        : tag === "invalid-encoded-text" && !("byte" in fields)
        ? "errorDetailInvalidEncodedTextNoByte"
        : tag === "avro-allocation-limit" && !("size" in fields)
          ? "errorDetailAvroAllocationLimitNoSize"
          : tag === "csv-row-field-count" && Number(fields.found) > Number(fields.expected)
          ? "errorDetailCsvRowFieldCountExtra"
          : tag === "csv-title-above-header" && "keepsOneColumn" in fields
          ? "errorDetailCsvTitleAboveHeaderOneColumn"
          : tag === "decoder-memory-limit" && !("declared" in fields)
            ? "errorDetailDecoderMemoryLimitNoDeclared"
            : baseKey;

  const params: Record<string, string> = { ...fields };
  if (tag === "decoder-memory-limit") {
    params.noun = t(
      fields.codec === "zstd" ? "errorDecoderWindow" : "errorDecoderDictionary",
    );
    params.advice = DECODER_ADVICE[fields.codec] ?? "";
  }
  for (const name of FOREIGN_DETAIL_PARAMETERS) {
    if (name in params) {
      params[name] = t("errorForeignQuote", { text: params[name] });
    }
  }
  for (const [name, keys] of Object.entries(DETAIL_PARAMETER_KEYS[tag] ?? {})) {
    if (!(name in params)) continue;
    const valueKey = keys[params[name]];
    if (valueKey === undefined) return null;
    params[name] = t(valueKey);
  }

  const template = tag === "csv-row-field-count" ? pluralForm(new Intl.PluralRules(t.lang), t(key), Number(fields.found)) : t(key);
  if (placeholders(template).some((name) => !(name in params))) return null;
  return interpolate(template, params);
}

const EXCEL_DATE_INPUT_FORMATS: Record<string, string> = {
  csv: "CSV",
  jsonl: "JSONL",
  parquet: "Parquet",
  arrow: "Arrow IPC",
  feather: "Arrow IPC",
};

function excelDateAdvice(t: Translator, path: string, value: string): string {
  const input = EXCEL_DATE_INPUT_FORMATS[path.split(".").pop()!.toLowerCase()];
  const inYearRange = /^(?!0000)\d{4}-/.test(value);
  const options = (inYearRange ? ["CSV", "JSONL", "Parquet"] : ["Parquet", "Arrow IPC"])
    .filter((option) => option !== input)
    .map((option) => (isRtl(t.lang) ? `\u2066${option}\u2069` : option));
  return new Intl.ListFormat(t.lang, { type: "disjunction" }).format(options);
}

export function errorBody(t: Translator, error: LocalizableError): string {
  return translatedBody(t, error) ?? (error.message || t("errorBodyUnknown"));
}

export function errorSentence(t: Translator, error: LocalizableError): string {
  return translatedBody(t, error) ?? errorTitle(t, error.kind, error.fields);
}

const OTHER_ENCODING: readonly string[] = ["not-utf8", "not-utf8-delimited"];

function translatedBody(t: Translator, error: LocalizableError): string | null {
  const fields = error.fields ?? {};
  const refused = refusedType(error.kind, fields);
  if (refused) return t(REASON_KEYS[refused.reason], { format: refused.name });
  if (error.kind === "internal" ? "detail" in fields : ERROR_TITLE_KEYS[error.kind] === "errorInternal") return t("errorBodyInternal");
  const key = errorBodyKey(error.kind, fields);
  if (key === null) return null;
  if (key === "errorBodyVerifyReadFailed" || key === "errorBodyVerifyImageMismatch") return t(key);

  const params: Record<string, string> = { place: t("inspect"), ...fields };
  if (error.kind === "verify-mismatch") {
    for (const name of ["expectedRows", "actualRows", "expectedColumns", "actualColumns"]) {
      if (name in params) params[name] = formatNumber(t.lang, Number(params[name]));
    }
  }
  for (const name of NAME_PARAMS) {
    if (name in params) params[name] = displayName(params[name]);
  }
  if (error.kind === "audio-refused" || error.kind === "archive-refused") {
    for (const [name, value] of Object.entries(params)) {
      if (/^\d+$/.test(value) && !(NAME_PARAMS as readonly string[]).includes(name)) params[name] = formatNumber(t.lang, Number(value));
    }
  }
  if (error.kind === "archive-refused" && params.format) params.format = params.format.toUpperCase();
  if (error.kind === "excel-date-out-of-range") {
    params.advice = excelDateAdvice(t, fields.path ?? "", fields.value ?? "");
  }
  if (error.kind === "excel-row-limit" && "rows" in params) {
    params.rows = formatNumber(t.lang, Number(params.rows));
  }
  if (key === "errorBodyExcelColumnNameLength") {
    params.length = formatNumber(t.lang, Number(params.length));
  }
  if (error.kind === "invalid-data" && OTHER_ENCODING.includes(params.detailTag)) {
    const detail = localizedDetail(t, params.detailTag, params.detail, params);
    return detail && `${capitalized(detail, t.lang)}${LANGUAGES[t.lang].fullStop}`;
  }
  const bodyNames = placeholders(t(key));
  for (const name of ["expected", "detail"]) {
    if (!(name in params) || !bodyNames.includes(name)) continue;
    const tag = params[`${name}Tag`];
    if (tag === undefined) {
      if (params[name] !== "") return null;
      continue;
    }
    const localized = localizedDetail(t, tag, params[name], params);
    if (localized === null) return null;
    params[name] = localized;
  }
  if (error.kind === "invalid-fixed-widths" && params.reason !== "with-markers") {
    params.limit = formatNumber(t.lang, Number(params.limit));
    params.reason = interpolate(t(FIXED_WIDTHS_REASON_KEYS[params.reason]), params);
  }
  for (const name of ["fromFamily", "toFamily"]) {
    if (!(name in params)) continue;
    const familyKey = FAMILY_KEYS[params[name]];
    if (familyKey === undefined) return null;
    params[name] = t(familyKey);
  }
  for (const name of ["option", "marker", "otherMarker"]) {
    if (!(name in params)) continue;
    const markerKey = DIALECT_MARKER_KEYS[params[name]];
    if (markerKey === undefined) return null;
    params[name] = t(markerKey);
  }

  const countField = COUNTED_BODY_FIELDS[key];
  const template = countField
    ? pluralForm(new Intl.PluralRules(t.lang), t(key), Number(params[countField]))
    : t(key);
  if (placeholders(template).some((name) => !(name in params))) return null;
  return interpolate(template, params);
}
