import { MESSAGES, errorBody, errorTitle, pluralForms, type TKey, type Translator } from "./i18n";
import { READ_AS_TYPES, declaredFallbacks } from "./components/table/readAs";
import { TYPE_KEYS } from "./components/table/types";
import { tagName } from "./tagNames";
import { LOSS_NOTE_KINDS, type AppError, type ConvertOutcome, type Diagnostic, type DiagnosticAction, type DiagnosticReason, type DesktopInspection, type NoteDetail, type NoteKind } from "./ipc.generated";

export type Message = {
  id: string;
  title: string;
  body?: string;
  details?: string[];
  detailsAreNames?: true;
  action?: { label: string; run: () => void };
  choices?: { label: string; line: string; run: () => void }[];
  tone?: "loss" | "note";
  once?: true;
  place?: { kind: "page" | "slide" | "cue" | "column"; id: number | string };
};

export const XLSX_MAX_DATA_ROWS = 1_048_575;

export const failureMessage = (error: AppError, t: Translator, place: TKey = "inspect"): Message => ({
  id: error.kind,
  title: errorTitle(t, error.kind, error.fields),
  body: errorBody(t, { ...error, fields: { ...error.fields, place: t(place) } }),
  tone: "loss",
});

const SEPARATOR_NAMES: Readonly<Record<string, TKey>> = {
  "\\t": "separatorTabs",
  ";": "separatorSemicolons",
  "|": "separatorPipes",
  ",": "separatorCommas",
};

const EXTENSION_DELIMITERS: Readonly<Record<string, string>> = { tsv: "\\t", psv: "|" };

const DIAGNOSTIC_TITLES: Readonly<Record<DiagnosticAction, TKey>> = {
  omitted: "noticeOmittedTitle",
  flattened: "noticeFlattenedTitle",
  substituted: "noticeSubstitutedTitle",
  normalized: "noticeNormalizedTitle",
  rasterized: "noticeRasterizedTitle",
  refused: "noticeRefusedTitle",
};

const DIAGNOSTIC_ORDER: readonly DiagnosticAction[] = ["refused", "omitted", "rasterized", "flattened", "substituted", "normalized"];

const PREDICTED_KINDS: readonly NoteKind[] = ["multiFrame", "frameChosen", "transparencyFlattened", "nonTabular", "suggestedDelimiter", "detectedEncoding"];

const HIDDEN_KINDS: readonly NoteKind[] = [
  "documentScope",
  "missingMarkersAsText",
  "statisticalFileReport",
  "geodataReport",
  "sparseColumns",
];

const FOUND_KINDS: readonly NoteKind[] = [
  "typeRecovery",
  "declaredTypeFallback",
  "emptyObjects",
  "colorProfileDropped",
  "svgFeaturesIgnored",
  "svgRasterisedInPlace",
  "colorModeConverted",
  "rawPreviewOnly",
  "rawPreviewColourUntagged",
  "missingGlyphs",
  "pdfTablesDetected",
  "pdfTablesLowConfidence",
  "uncalculatedFormulas",
  "typeNormalized",
  "valueDetailLost",
  "serialDatesKept",
  "nonFiniteEmptied",
  "nonFiniteAsText",
  "integerPrecision",
  "decimalPrecision",
  "timestampPrecision",
  "timestampZoneDropped",
  "emptyStringsAsNull",
  "blankHeaderRenamed",
  "titleLineAsHeader",
  "numbersAsText",
  "emptyTableColumnsNotStored",
  "embeddedBinaryNotCarried",
  "calendarPartsDropped",
  "audioResampled",
  "audioChannelsDuplicated",
  "audioChannelsMixed",
  "audioBitDepthReduced",
  "audioTagsDropped",
  "audioGenerationLoss",
  "audioLossyEncode",
  "audioFramesSkipped",
  "audioEndMissing",
  "audioSpeakersMoved",
  "gifBytesSkipped",
  "jsonListsLeftOut",
  "jsonMembersLeftOut",
  "addonLoss",
  "addonNote",
  "archiveSpecialDropped",
  "archiveHardlinksCopied",
  "archiveTimesRounded",
  "archiveTimesClamped",
  "archiveModesDropped",
  "archiveOwnersDropped",
  "archiveXattrsDropped",
  "archiveWindowsNames",
  "archiveCaseCollisions",
  "archiveGzipMembers",
  "archiveIsoNames",
  "archiveDataAfterEnd",
  "archiveUdfNotRead",
  "captionConstructsDropped",
  "captionTimingKept",
  "captionTimesRounded",
  "captionTextAsMarkup",
  "captionTextEmpty",
  "videoStreamsDropped",
  "videoChaptersDropped",
  "videoMetadataDropped",
  "videoBrandFound",
  "videoAudioCopied",
  "videoAudioReencoded",
  "fontBlocksDropped",
  "fontMemberChosen",
  "modelFeaturesDropped",
  "modelRepresentationChanged",
  "videoStreamDamage",
  "slideObjectsUnsupported",
  "slideContentNotDrawn",
  "slideFontsSubstituted",
  "hiddenSlidesIncluded",
  "slideChosen",
  "sheetChosen",
  "emptySheetsSkipped",
  "pdfGraphicsNotReproduced",
  "pdfSlidesPositioned",
  "labelsLeftOut",
  "cameraDataNotCarried",
  "contentLeftOut",
  "geodataDropped",
  "comicEntriesIgnored",
];

const NAMED_NOTICES: readonly { kind: NoteKind; id: string; title: TKey; body: TKey }[] = [
  { kind: "pdfTablesDetected", id: "pdf-tables-detected", title: "noticePdfTablesTitle", body: "noticePdfTablesBody" },
  { kind: "pdfTablesLowConfidence", id: "pdf-tables-low-confidence", title: "noticePdfTablesLowTitle", body: "noticePdfTablesLowBody" },
  { kind: "emptySheetsSkipped", id: "empty-sheets-skipped", title: "noticeEmptySheetsSkippedTitle", body: "noticeEmptySheetsSkippedBody" },
];

const LEFT_OUT_NOTICES: readonly { kind: NoteKind; id: string; title: TKey; body: TKey }[] = [
  { kind: "embeddedBinaryNotCarried", id: "embedded-binary-not-carried", title: "noticeEmbeddedBinaryTitle", body: "noticeEmbeddedBinaryBody" },
  { kind: "calendarPartsDropped", id: "calendar-parts-dropped", title: "noticeCalendarPartsTitle", body: "noticeCalendarPartsBody" },
];

const COLUMN_NOTICES: readonly { kind: NoteKind; id: string; title: TKey; body: TKey }[] = [
  { kind: "modelFeaturesDropped", id: "model-features-dropped", title: "noticeModelFeaturesDroppedTitle", body: "noticeModelFeaturesDroppedBody" },
  { kind: "modelRepresentationChanged", id: "model-representation-changed", title: "noticeModelRepresentationChangedTitle", body: "noticeModelRepresentationChangedBody" },
  { kind: "fontBlocksDropped", id: "font-blocks-dropped", title: "noticeFontBlocksDroppedTitle", body: "noticeFontBlocksDroppedBody" },
  { kind: "uncalculatedFormulas", id: "uncalculated-formulas", title: "noticeFormulasTitle", body: "noticeFormulasBody" },
  { kind: "typeNormalized", id: "type-normalized", title: "noticeTypeNormalizedTitle", body: "noticeTypeNormalizedBody" },
  { kind: "valueDetailLost", id: "value-detail-lost", title: "noticeValueDetailLostTitle", body: "noticeValueDetailLostBody" },
  { kind: "serialDatesKept", id: "serial-dates-kept", title: "noticeSerialDatesTitle", body: "noticeSerialDatesBody" },
  { kind: "nonFiniteEmptied", id: "non-finite-emptied", title: "noticeNonFiniteTitle", body: "noticeNonFiniteBody" },
  { kind: "nonFiniteAsText", id: "non-finite-as-text", title: "noticeNonFiniteTextTitle", body: "noticeNonFiniteTextBody" },
  { kind: "integerPrecision", id: "integer-precision", title: "noticeIntegerPrecisionTitle", body: "noticeIntegerPrecisionBody" },
  { kind: "decimalPrecision", id: "decimal-precision", title: "noticeDecimalPrecisionTitle", body: "noticeDecimalPrecisionBody" },
  { kind: "timestampPrecision", id: "timestamp-precision", title: "noticeTimestampPrecisionTitle", body: "noticeTimestampPrecisionBody" },
  { kind: "timestampZoneDropped", id: "timestamp-zone-dropped", title: "noticeTimestampZoneDroppedTitle", body: "noticeTimestampZoneDroppedBody" },
  { kind: "emptyStringsAsNull", id: "empty-strings-as-null", title: "noticeEmptyStringsTitle", body: "noticeEmptyStringsBody" },
  { kind: "blankHeaderRenamed", id: "blank-header-renamed", title: "noticeBlankHeaderTitle", body: "noticeBlankHeaderBody" },
  { kind: "numbersAsText", id: "numbers-as-text", title: "noticeNumbersAsTextTitle", body: "noticeNumbersAsTextBody" },
  { kind: "titleLineAsHeader", id: "title-line-as-header", title: "noticeTitleLineTitle", body: "noticeTitleLineBody" },
  { kind: "emptyTableColumnsNotStored", id: "empty-table-columns-not-stored", title: "noticeEmptyTableTitle", body: "noticeEmptyTableBody" },
  { kind: "labelsLeftOut", id: "labels-left-out", title: "noticeLabelsLeftOutTitle", body: "noticeLabelsLeftOutBody" },
];

const VIDEO_NOTICES: readonly { kind: NoteKind; id: string; title: TKey; body: TKey }[] = [
  { kind: "videoStreamsDropped", id: "video-streams-dropped", title: "noticeVideoStreamsDroppedTitle", body: "noticeVideoStreamsDroppedBody" },
  { kind: "videoChaptersDropped", id: "video-chapters-dropped", title: "noticeVideoChaptersDroppedTitle", body: "noticeVideoChaptersDroppedBody" },
  { kind: "videoMetadataDropped", id: "video-metadata-dropped", title: "noticeVideoMetadataDroppedTitle", body: "noticeVideoMetadataDroppedBody" },
  { kind: "videoBrandFound", id: "video-brand-found", title: "noticeVideoBrandFoundTitle", body: "noticeVideoBrandFoundBody" },
  { kind: "videoAudioCopied", id: "video-audio-copied", title: "noticeVideoAudioCopiedTitle", body: "noticeVideoAudioCopiedBody" },
  { kind: "videoAudioReencoded", id: "video-audio-reencoded", title: "noticeVideoAudioReencodedTitle", body: "noticeVideoAudioReencodedBody" },
  { kind: "videoStreamDamage", id: "video-stream-damage", title: "noticeVideoStreamDamageTitle", body: "noticeVideoStreamDamageBody" },
];

const AUDIO_NOTICES: readonly { kind: NoteKind; id: string; title: TKey; body: TKey }[] = [
  { kind: "audioResampled", id: "audio-resampled", title: "noticeAudioResampledTitle", body: "noticeAudioResampledBody" },
  { kind: "audioChannelsDuplicated", id: "audio-channels-duplicated", title: "noticeAudioChannelsDuplicatedTitle", body: "noticeAudioChannelsDuplicatedBody" },
  { kind: "audioChannelsMixed", id: "audio-channels-mixed", title: "noticeAudioChannelsMixedTitle", body: "noticeAudioChannelsMixedBody" },
  { kind: "audioBitDepthReduced", id: "audio-bit-depth-reduced", title: "noticeAudioBitDepthTitle", body: "noticeAudioBitDepthBody" },
  { kind: "audioGenerationLoss", id: "audio-generation-loss", title: "noticeAudioGenerationLossTitle", body: "noticeAudioGenerationLossBody" },
  { kind: "audioLossyEncode", id: "audio-lossy-encode", title: "noticeAudioLossyTitle", body: "noticeAudioLossyBody" },
  { kind: "audioEndMissing", id: "audio-end-missing", title: "noticeAudioEndMissingTitle", body: "noticeAudioEndMissingBody" },
  { kind: "audioSpeakersMoved", id: "audio-speakers-moved", title: "noticeAudioSpeakersMovedTitle", body: "noticeAudioSpeakersMovedBody" },
];

const ARCHIVE_NOTICES: readonly { kind: NoteKind; id: string; title: TKey; body: TKey }[] = [
  { kind: "addonLoss", id: "addon-loss", title: "noticeAddonLossTitle", body: "noticeAddonLossBody" },
  { kind: "addonNote", id: "addon-note", title: "noticeAddonNoteTitle", body: "noticeAddonNoteBody" },
  { kind: "jsonListsLeftOut", id: "json-lists-left-out", title: "noticeJsonListsLeftOutTitle", body: "noticeJsonListsLeftOutBody" },
  { kind: "jsonMembersLeftOut", id: "json-members-left-out", title: "noticeJsonMembersLeftOutTitle", body: "noticeJsonMembersLeftOutBody" },
  { kind: "archiveSpecialDropped", id: "archive-special-dropped", title: "noticeArchiveSpecialDroppedTitle", body: "noticeArchiveSpecialDroppedBody" },
  { kind: "archiveHardlinksCopied", id: "archive-hardlinks-copied", title: "noticeArchiveHardlinksCopiedTitle", body: "noticeArchiveHardlinksCopiedBody" },
  { kind: "archiveTimesRounded", id: "archive-times-rounded", title: "noticeArchiveTimesRoundedTitle", body: "noticeArchiveTimesRoundedBody" },
  { kind: "archiveTimesClamped", id: "archive-times-clamped", title: "noticeArchiveTimesClampedTitle", body: "noticeArchiveTimesClampedBody" },
  { kind: "archiveModesDropped", id: "archive-modes-dropped", title: "noticeArchiveModesDroppedTitle", body: "noticeArchiveModesDroppedBody" },
  { kind: "archiveOwnersDropped", id: "archive-owners-dropped", title: "noticeArchiveOwnersDroppedTitle", body: "noticeArchiveOwnersDroppedBody" },
  { kind: "archiveXattrsDropped", id: "archive-xattrs-dropped", title: "noticeArchiveXattrsDroppedTitle", body: "noticeArchiveXattrsDroppedBody" },
  { kind: "archiveWindowsNames", id: "archive-windows-names", title: "noticeArchiveWindowsNamesTitle", body: "noticeArchiveWindowsNamesBody" },
  { kind: "archiveCaseCollisions", id: "archive-case-collisions", title: "noticeArchiveCaseCollisionsTitle", body: "noticeArchiveCaseCollisionsBody" },
  { kind: "archiveGzipMembers", id: "archive-gzip-members", title: "noticeArchiveGzipMembersTitle", body: "noticeArchiveGzipMembersBody" },
  { kind: "archiveIsoNames", id: "archive-iso-names", title: "noticeArchiveIsoNamesTitle", body: "noticeArchiveIsoNamesBody" },
  { kind: "archiveDataAfterEnd", id: "archive-data-after-end", title: "noticeArchiveDataAfterEndTitle", body: "noticeArchiveDataAfterEndBody" },
  { kind: "archiveUdfNotRead", id: "archive-udf-not-read", title: "noticeArchiveUdfNotReadTitle", body: "noticeArchiveUdfNotReadBody" },
  { kind: "geodataDropped", id: "geodata-dropped", title: "noticeGeodataDroppedTitle", body: "noticeGeodataDroppedBody" },
  { kind: "comicEntriesIgnored", id: "comic-entries-ignored", title: "noticeComicEntriesTitle", body: "noticeComicEntriesBody" },
];

export function captionName(prefix: string, name: string, t: Translator): string | null {
  const key = `${prefix}${name.split("-").map((part) => part.charAt(0).toUpperCase() + part.slice(1)).join("")}`;
  return Object.hasOwn(MESSAGES.en, key) ? t(key as TKey) : null;
}

function captionItems(details: NoteDetail[], kind: NoteKind, prefix: string, t: Translator): string[] {
  return details.flatMap((detail) => {
    if (detail.kind !== kind || !detail.key) return [];
    return [t("captionItem", { name: captionName(prefix, detail.key, t) ?? detail.key, times: detail.count ?? 0 })];
  });
}

const SLIDE_NOTICES: readonly { kind: NoteKind; id: string; title: TKey; body: TKey }[] = [
  { kind: "slideObjectsUnsupported", id: "slide-objects-unsupported", title: "noticeSlideObjectsTitle", body: "noticeSlideObjectsBody" },
  { kind: "slideContentNotDrawn", id: "slide-content-not-drawn", title: "noticeSlideNotDrawnTitle", body: "noticeSlideNotDrawnBody" },
  { kind: "slideFontsSubstituted", id: "slide-fonts-substituted", title: "noticeSlideFontsTitle", body: "noticeSlideFontsBody" },
  { kind: "hiddenSlidesIncluded", id: "hidden-slides-included", title: "noticeHiddenSlidesTitle", body: "noticeHiddenSlidesBody" },
  { kind: "slideChosen", id: "slide-chosen", title: "noticeSlideChosenTitle", body: "noticeSlideChosenBody" },
  { kind: "fontMemberChosen", id: "font-member-chosen", title: "noticeFontMemberChosenTitle", body: "noticeFontMemberChosenBody" },
  { kind: "pdfGraphicsNotReproduced", id: "pdf-graphics-not-reproduced", title: "noticePdfGraphicsTitle", body: "noticePdfGraphicsBody" },
  { kind: "pdfSlidesPositioned", id: "pdf-slides-positioned", title: "noticePdfSlidesTitle", body: "noticePdfSlidesBody" },
];

const LEFT_OUT_OF_PPTX: Partial<Record<NoteKind, { title: TKey; body: TKey }>> = {
  slideObjectsUnsupported: { title: "noticeSlideObjectsLeftTitle", body: "noticeSlideObjectsLeftBody" },
  slideContentNotDrawn: { title: "noticeSlideContentLeftTitle", body: "noticeSlideContentLeftBody" },
};

export function separatorName(delimiter: string, t: Translator): string {
  const key = SEPARATOR_NAMES[delimiter];
  return key ? t(key) : `“${delimiter}”`;
}

function extensionDelimiter(extension: string): string {
  return EXTENSION_DELIMITERS[extension.toLowerCase()] ?? ",";
}

function separatorMessage(delimiter: string, own: string, t: Translator, place: TKey = "inspect"): Message {
  const name = separatorName(delimiter, t);
  return { id: "separator", title: t("noticeSeparatorTitle", { name }), body: t("noticeSeparatorBody", { own: separatorName(own, t), place: t(place) }) };
}

function encodingMessage(name: string, t: Translator, place: TKey = "inspect"): Message {
  return { id: "encoding", title: t("noticeEncodingTitle", { name }), body: t("noticeEncodingBody", { place: t(place) }) };
}

function notTableMessage(t: Translator, place: TKey = "inspect"): Message {
  return { id: "not-a-table", title: t("noticeNotTableTitle"), body: t("noticeNotTableBody", { place: t(place) }) };
}

function detectedEncoding(info: DesktopInspection, t: Translator): Message[] {
  const reading = info.textReading;
  return reading?.encodingSource === "detected" ? [encodingMessage(reading.encoding, t)] : [];
}

function encodingChoice(info: DesktopInspection, t: Translator, readAs?: (encoding: string) => void): Message[] {
  const choices = info.textReading?.encodingChoices;
  if (!choices || !readAs) return detectedEncoding(info, t);
  const [{ name }, { name: other }] = choices;
  return [{
    id: "encoding",
    title: t("noticeEncodingChoiceTitle", { name, other }),
    body: t("noticeEncodingChoiceBody"),
    choices: choices.map((choice) => ({
      label: t("noticeEncodingChoiceAction", { name: choice.name }),
      line: choice.line,
      run: () => readAs(choice.value),
    })),
  }];
}

export function reasonKey(id: string): string {
  return `reason${id.split("-").map((part) => part.charAt(0).toUpperCase() + part.slice(1)).join("")}`;
}

function reasonText(reason: DiagnosticReason, t: Translator): string | null {
  const key = reasonKey(reason.id);
  const template = (MESSAGES.en as Record<string, string>)[key];
  if (template === undefined) return null;
  const params = reason.params as Record<string, string | number>;
  if ([...template.matchAll(/\{(\w+)\}/g)].some((match) => !(match[1] in params))) return null;
  if (pluralForms(template) && typeof params.count !== "number") return null;
  return t(key as TKey, params);
}

export function diagnosticDetail(diagnostic: Diagnostic, t: Translator): string {
  const where = diagnostic.location.page === null ? "" : `${t("detailPage", { page: diagnostic.location.page })} · `;
  const sentence = (diagnostic.reason && reasonText(diagnostic.reason, t)) ?? `${diagnostic.construct}: ${diagnostic.message}`;
  return `${where}${sentence}`;
}

export function diagnosticMessages(diagnostics: Diagnostic[], t: Translator, skip: ReadonlySet<DiagnosticAction> = new Set()): Message[] {
  return DIAGNOSTIC_ORDER.filter((action) => !skip.has(action)).flatMap((action) => {
    const group = diagnostics.filter((diagnostic) => diagnostic.action === action);
    if (group.length === 0) return [];
    return [{
      id: `diagnostic-${action}`,
      title: t(DIAGNOSTIC_TITLES[action], { count: group.length }),
      details: group.map((diagnostic) => diagnosticDetail(diagnostic, t)),
    }];
  });
}

export function predictedActions(info: DesktopInspection, target: string): Set<DiagnosticAction> {
  const actions = new Set<DiagnosticAction>();
  if (info.pdf && info.pdf.imageFallbackPages > 0) actions.add("rasterized");
  if (info.pdf && target === "docx") actions.add("flattened");
  if (target === "plain-text") actions.add("flattened");
  return actions;
}

export function hasAlpha(colorType: string): boolean {
  return /^(la|rgba)/i.test(colorType);
}

export function framesOptionKey(target: string): TKey {
  return target === "pdf" ? "allFramesInPdf" : "allFrames";
}

export function framesNeedOption(info: DesktopInspection, target: string): boolean {
  return !!info.image && info.image.frames > 1 && !(info.format === "tiff" && target === "pdf");
}

export function slidesNeedOption(info: DesktopInspection, target: string): boolean {
  return !!info.presentation && info.presentation.slides > 1 && (target === "png" || target === "jpg");
}

const MEMBER_TARGETS = ["ttf", "otf", "woff", "woff2"];

export function membersNeedOption(info: DesktopInspection, target: string): boolean {
  return (info.font?.members ?? 0) > 1 && MEMBER_TARGETS.includes(target);
}

export function railMessages(info: DesktopInspection, target: string, allFrames: boolean, t: Translator): Message[] {
  const messages: Message[] = [];
  if (info.pdf && target === "docx") {
    messages.push({ id: "pdf-reflow", title: t("noticePdfReflowTitle"), body: t("noticePdfReflowBody") });
  }
  if (info.pdf && info.pdf.imageFallbackPages > 0) {
    const pages = info.pdf.diagnostics.filter((d) => d.action === "rasterized" && d.location.page !== null);
    messages.push({
      id: "pdf-scanned",
      title: t("noticeScannedTitle", { count: info.pdf.imageFallbackPages }),
      body: t("noticeScannedBody"),
      details: pages.length > 0 ? pages.map((d) => diagnosticDetail(d, t)) : undefined,
    });
  }
  if (target === "plain-text") {
    messages.push({ id: "plain-text", title: t("noticePlainTextTitle"), body: t("noticePlainTextBody") });
  }
  messages.push(...diagnosticMessages(knownDiagnostics(info), t, predictedActions(info, target)));
  if (info.image && target === "jpg" && (info.image.transparent ?? hasAlpha(info.image.colorType))) {
    messages.push(
      info.image.transparent
        ? { id: "transparency-lost", title: t("noticeTransparencyTitle"), body: t("noticeTransparencyBody") }
        : { id: "transparency", title: t("transparencyMaybe"), body: t("transparencyMaybeBody") },
    );
  }
  if (info.image && framesNeedOption(info, target) && !allFrames) {
    messages.push({
      id: "frames",
      title: t("noticeFramesTitle", { count: info.image.frames }),
      body: t("noticeFramesBody", { option: t(framesOptionKey(target)) }),
    });
  }
  if (target === "xlsx" && info.rowCount !== null && info.rowCount > XLSX_MAX_DATA_ROWS) {
    messages.push({
      id: "excel-rows",
      title: t("noticeExcelRowsTitle"),
      body: t("noticeExcelRowsBody", { max: XLSX_MAX_DATA_ROWS, count: info.rowCount }),
    });
  }
  return messages;
}

export function dataMessages(info: DesktopInspection, t: Translator, readWith: (delimiter: string) => void, readAs?: (encoding: string) => void): Message[] {
  const messages: Message[] = [];
  if (info.looksNonTabular) messages.push(notTableMessage(t));
  if (info.skippedEmptySheet) {
    messages.push({
      id: "empty-first-sheet",
      title: t("noticeEmptyFirstSheetTitle"),
      body: t("noticeEmptyFirstSheetBody", { name: info.inspectedSheet ?? "" }),
    });
  }
  messages.push(...encodingChoice(info, t, readAs));
  const delimiter = info.suggestedDelimiter;
  if (delimiter) {
    const own = extensionDelimiter(info.format);
    messages.push({
      ...separatorMessage(delimiter, own, t),
      body: undefined,
      action: { label: t("noticeSeparatorAction", { name: separatorName(own, t) }), run: () => readWith(own) },
    });
  }
  const inUse = info.textReading?.delimiter;
  if (inUse && !delimiter && !info.looksNonTabular && info.columns.length === 1) {
    messages.push({
      id: "one-column",
      title: t("noticeOneColumnTitle"),
      body: t("noticeOneColumnBody", { name: separatorName(inUse, t) }),
    });
  }
  return [...messages, ...kindMessages(info.noteDetails, t)];
}

function columnsOf(details: NoteDetail[], kind: NoteKind): string[] {
  return [...new Set(details.filter((detail) => detail.kind === kind).flatMap((detail) => detail.columns))];
}

const isLoss = ({ kind }: NoteDetail) => LOSS_NOTE_KINDS.includes(kind);

export function foundMessages(details: NoteDetail[], t: Translator, to = ""): Message[] {
  const losses = new Set(kindMessages(details.filter(isLoss), t, to).map((message) => message.id));
  return kindMessages(details, t, to).map((message) => (losses.has(message.id) ? { ...message, tone: "loss" } : message));
}

function kindMessages(details: NoteDetail[], t: Translator, to = ""): Message[] {
  if (details.length === 0) return [];
  const messages: Message[] = [];
  const asText = columnsOf(details, "typeRecovery");
  if (asText.length > 0) {
    const rows = details.find((detail) => detail.kind === "typeRecovery")?.count ?? 0;
    messages.push({
      id: "read-as-text",
      title: t("noticeReadAsTextTitle", { count: asText.length }),
      body: t("noticeReadAsTextRowBody", { rows }),
      details: asText,
      detailsAreNames: true,
    });
  }
  for (const { column, readAs, line } of declaredFallbacks(details)) {
    messages.push({
      id: `kept-as-text:${column}`,
      title: t("noticeKeptAsTextTitle", { column }),
      body: t(line === null ? "typeFallbackLineAny" : "typeFallbackLine", { type: t(TYPE_KEYS[READ_AS_TYPES[readAs]]), n: line ?? 0 }),
    });
  }
  const empty = columnsOf(details, "emptyObjects");
  if (empty.length > 0) {
    messages.push({
      id: "empty-objects",
      title: t("noticeEmptyObjectsTitle", { count: empty.length }),
      body: t("noticeEmptyObjectsBody"),
      details: empty,
      detailsAreNames: true,
    });
  }
  if (details.some((detail) => detail.kind === "colorProfileDropped")) {
    messages.push({ id: "color-profile-dropped", title: t("noticeColorProfileTitle"), body: t("noticeColorProfileBody") });
  }
  if (details.some((detail) => detail.kind === "svgFeaturesIgnored")) {
    messages.push({ id: "svg-features-ignored", title: t("noticeSvgIgnoredTitle"), body: t("noticeSvgIgnoredBody") });
  }
  if (details.some((detail) => detail.kind === "svgRasterisedInPlace")) {
    messages.push({ id: "svg-rasterised-in-place", title: t("noticeSvgRasterisedTitle"), body: t("noticeSvgRasterisedBody") });
  }
  if (details.some((detail) => detail.kind === "colorModeConverted")) {
    messages.push({ id: "color-mode-converted", title: t("noticeColorModeTitle"), body: t("noticeColorModeBody") });
  }
  if (details.some((detail) => detail.kind === "rawPreviewOnly")) {
    messages.push({ id: "raw-preview-only", title: t("noticeRawPreviewTitle"), body: t("noticeRawPreviewBody") });
  }
  if (details.some((detail) => detail.kind === "rawPreviewColourUntagged")) {
    messages.push({ id: "raw-preview-colour-untagged", title: t("noticeRawColourTitle"), body: t("noticeRawColourBody") });
  }
  if (details.some((detail) => detail.kind === "cameraDataNotCarried")) {
    messages.push({ id: "camera-data-not-carried", title: t("noticeCameraDataTitle"), body: t("noticeCameraDataBody") });
  }
  for (const { kind, key, count } of details) {
    if (kind === "contentLeftOut" && key) {
      messages.push({ id: `content-left-out-${key}`, title: t("noticeContentLeftOutTitle", { count: count ?? 1, name: key }), body: t("noticeContentLeftOutBody") });
    }
  }
  const missing = details.find((detail) => detail.kind === "missingGlyphs");
  if (missing) {
    messages.push({
      id: "missing-glyphs",
      title: t("noticeMissingGlyphsTitle", { count: missing.count ?? 1 }),
      body: t("noticeMissingGlyphsBody"),
    });
  }
  for (const { kind, id, title, body } of NAMED_NOTICES) {
    const sheets = columnsOf(details, kind);
    if (sheets.length > 0) messages.push({ id, title: t(title, { count: sheets.length }), body: t(body), details: sheets, detailsAreNames: true });
  }
  for (const { kind, id, ...drawn } of [...AUDIO_NOTICES, ...VIDEO_NOTICES, ...SLIDE_NOTICES]) {
    const { title, body } = (to === "pptx" && LEFT_OUT_OF_PPTX[kind]) || drawn;
    if (details.some((detail) => detail.kind === kind)) messages.push({ id, title: t(title), body: t(body) });
  }
  const sheetsLeft = details.filter((detail) => detail.kind === "sheetChosen").reduce((sum, detail) => sum + (detail.count ?? 0), 0);
  if (sheetsLeft > 0) messages.push({ id: "sheet-chosen", title: t("noticeSheetChosenTitle", { count: sheetsLeft }), body: t("noticeSheetChosenBody") });
  const constructs = captionItems(details, "captionConstructsDropped", "captionConstruct", t);
  if (constructs.length > 0) {
    messages.push({
      id: "caption-constructs-dropped",
      title: t("noticeCaptionConstructsTitle"),
      body: t("noticeCaptionConstructsBody", { items: constructs.join(t("listSeparator")) }),
    });
  }
  if (details.some((detail) => detail.kind === "captionTextAsMarkup" && detail.key === "MicroDVD-line-break")) {
    messages.push({
      id: "caption-microdvd-bar",
      title: t("noticeMicroDvdBarTitle"),
      body: t("noticeMicroDvdBarBody", { bar: "|" }),
    });
  }
  const timing = captionItems(details, "captionTimingKept", "captionTiming", t);
  if (timing.length > 0) {
    messages.push({
      id: "caption-timing-kept",
      title: t("noticeCaptionTimingTitle"),
      body: t("noticeCaptionTimingBody", { items: timing.join(t("listSeparator")) }),
    });
  }
  const rounded = details.find((detail) => detail.kind === "captionTimesRounded");
  if (rounded) {
    messages.push({
      id: "caption-times-rounded",
      title: t("noticeCaptionRoundedTitle"),
      body: t("noticeCaptionRoundedBody"),
    });
  }
  const markup = details.find((detail) => detail.kind === "captionTextAsMarkup" && detail.key !== "MicroDVD-line-break");
  if (markup) {
    const sbv = markup.key === "SBV";
    const body = markup.key === "LRC" ? "noticeCaptionWordTimeBody" : "noticeCaptionMarkupBody";
    messages.push({
      id: "caption-text-as-markup",
      title: t(sbv ? "noticeCaptionSbvTitle" : "noticeCaptionMarkupTitle"),
      body: t(sbv ? "noticeCaptionSbvBody" : body),
    });
  }
  if (details.some((detail) => detail.kind === "captionTextEmpty")) {
    messages.push({ id: "caption-text-empty", title: t("noticeCaptionTextEmptyTitle"), body: t("noticeCaptionTextEmptyBody") });
  }
  const fields = columnsOf(details, "audioTagsDropped").map((field) => tagName(field, t));
  if (details.some((detail) => detail.kind === "audioTagsDropped")) {
    messages.push({
      id: "audio-tags-dropped",
      title: t("noticeAudioTagsDroppedTitle", { count: fields.length }),
      body: t("noticeAudioTagsDroppedBody"),
      details: fields.length > 0 ? fields : undefined,
      detailsAreNames: true,
    });
  }
  const skipped = details.find((detail) => detail.kind === "audioFramesSkipped");
  if (skipped) {
    messages.push({
      id: "audio-frames-skipped",
      title: t("noticeAudioFramesSkippedTitle", { count: skipped.count ?? 1 }),
      body: t("noticeAudioFramesSkippedBody"),
    });
  }
  const strays = details.find((detail) => detail.kind === "gifBytesSkipped");
  if (strays) {
    messages.push({
      id: "gif-bytes-skipped",
      title: t("noticeGifBytesSkippedTitle", { count: strays.count ?? 1 }),
      body: t("noticeGifBytesSkippedBody"),
    });
  }
  for (const { kind, id, title, body } of ARCHIVE_NOTICES) {
    const found = details.filter((detail) => detail.kind === kind);
    if (found.length === 0) continue;
    const count = found.reduce((sum, detail) => sum + (detail.count ?? 1), 0);
    messages.push({ id, title: t(title, { count }), body: t(body) });
  }
  for (const { kind, id, title, body } of COLUMN_NOTICES) {
    const columns = columnsOf(details, kind);
    if (columns.length === 0) continue;
    const count = ["typeNormalized", "valueDetailLost", "emptyTableColumnsNotStored"].includes(kind) ? columns.length : details.filter((detail) => detail.kind === kind).reduce((sum, detail) => sum + (detail.count ?? 0), 0);
    messages.push({ id, title: t(title, { count }), body: t(body), details: columns, detailsAreNames: true });
  }
  for (const { kind, id, title, body } of LEFT_OUT_NOTICES) {
    const count = details.reduce((sum, detail) => sum + (detail.kind === kind ? (detail.count ?? 0) : 0), 0);
    if (count > 0) messages.push({ id, title: t(title, { count }), body: t(body) });
  }
  return messages;
}

export function columnFlags(details: NoteDetail[], t: Translator): Map<string, string> {
  const flags = new Map<string, string>();
  for (const column of columnsOf(details, "emptyObjects")) flags.set(column, t("columnEmptyObjects"));
  for (const column of columnsOf(details, "typeRecovery")) flags.set(column, t("columnReadAsText"));
  return flags;
}

export function backgroundFacts(notes: string[] = [], details: NoteDetail[] = [], t: Translator): string[] {
  const hidden: ReadonlySet<NoteKind> = new Set([...PREDICTED_KINDS, ...FOUND_KINDS, ...HIDDEN_KINDS]);
  return notes.flatMap((note, i) => {
    const detail = details[i];
    if (!detail) return [note];
    if (detail.kind === "jsonWrapper" && detail.key) return [t("factJsonList", { key: detail.key })];
    if (detail.kind === "deletedRecordsSkipped") return [t("factDeletedRecords", { count: detail.count ?? 0 })];
    return hidden.has(detail.kind) ? [] : [note];
  });
}

export function readingMessages(details: NoteDetail[], input: string, t: Translator, place: TKey = "inspect"): Message[] {
  const own = extensionDelimiter(input.split(".").pop() ?? "");
  const separators = details.flatMap((detail) =>
    detail.kind === "suggestedDelimiter" && detail.key ? [separatorMessage(detail.key, own, t, place)] : [],
  );
  const encodings = details.flatMap((detail) =>
    detail.kind === "detectedEncoding" && detail.key ? [encodingMessage(detail.key, t, place)] : [],
  );
  const untabular = details.some((detail) => detail.kind === "nonTabular") ? [notTableMessage(t, place)] : [];
  return [...encodings.slice(0, 1), ...separators.slice(0, 1), ...untabular];
}

export const lost = (id: string, title: string, body?: string): Message => ({ id, title, body, tone: "loss" });

const FLATTENED: Partial<Record<string, { title: TKey; body: TKey }>> = {
  jpg: { title: "changedTransparency", body: "noticeTransparencyBody" },
  gif: { title: "changedPartialTransparency", body: "changedPartialTransparencyBody" },
};

export function madeWhite(details: NoteDetail[] = [], target: string, t: Translator): Message[] {
  const words = FLATTENED[target];
  return words && details.some((detail) => detail.kind === "transparencyFlattened") ? [lost("transparency", t(words.title), t(words.body))] : [];
}

export function batchRowMessages(details: NoteDetail[] = [], diagnostics: Diagnostic[] = [], t: Translator, input = "", output = ""): Message[] {
  const frames = details.find((detail) => detail.kind === "frameChosen");
  return [
    ...readingMessages(details, input, t),
    ...(frames ? [lost("frames", t("changedFrames", { count: frames.count ?? 0 }))] : []),
    ...madeWhite(details, /\.gif$/i.test(output) ? "gif" : "jpg", t),
    ...foundMessages(details, t),
    ...diagnosticMessages(diagnostics, t),
  ];
}

export function knownDiagnostics(info: DesktopInspection): Diagnostic[] {
  return info.document?.diagnostics ?? info.pdf?.diagnostics ?? [];
}

function diagnosticKey(d: Diagnostic): string {
  return JSON.stringify([d.action, d.construct, d.location.page, d.message]);
}

export function freshDiagnostics(info: DesktopInspection, outcome: ConvertOutcome, to: string): Diagnostic[] {
  const seen = new Set(knownDiagnostics(info).map(diagnosticKey));
  const predicted = predictedActions(info, to);
  return (outcome.document?.diagnostics ?? []).filter((d) => !predicted.has(d.action) && !seen.has(diagnosticKey(d)));
}

export function doneMessages(info: DesktopInspection, outcome: ConvertOutcome, to: string, t: Translator): Message[] {
  const flagged = new Set(info.noteDetails.flatMap((detail) => detail.columns.map((column) => `${detail.kind}:${column}`)));
  const details = (outcome.noteDetails ?? []).map((detail) => ({
    ...detail,
    columns:
      detail.kind === "declaredTypeFallback" || isLoss(detail)
        ? detail.columns
        : detail.columns.filter((column) => !flagged.has(`${detail.kind}:${column}`)),
  }));
  return [...detectedEncoding(info, t), ...foundMessages(details, t, to), ...diagnosticMessages(freshDiagnostics(info, outcome, to), t)];
}

export function unexplainedNotes(notes: string[] = [], details: NoteDetail[] = []): string[] {
  return notes.filter((_, i) => !details[i]);
}

export const NOTICE_TITLE_KEYS: readonly TKey[] = [
  "noticeKeptAsTextTitle",
  "noticeNotTableTitle",
  "noticeOneColumnTitle",
  "noticeSeparatorTitle",
  "noticeEncodingTitle",
  "noticeEncodingChoiceTitle",
  "noticePdfReflowTitle",
  "noticeScannedTitle",
  "scannedPage",
  "scannedPages",
  "scannedDonePage",
  "scannedDonePages",
  "scannedOutPage",
  "scannedOutPages",
  "noticePlainTextTitle",
  "noticeTransparencyTitle",
  "transparencyMaybe",
  "changedPlainText",
  "changedTransparency",
  "changedPartialTransparency",
  "noticeFramesTitle",
  "noticeExcelRowsTitle",
  "noticeReadAsTextTitle",
  "noticeEmptyObjectsTitle",
  "noticeColorProfileTitle",
  "noticeSvgIgnoredTitle",
  "noticeSvgRasterisedTitle",
  "noticeColorModeTitle",
  "noticeRawPreviewTitle",
  "noticeRawColourTitle",
  "noticeCameraDataTitle",
  "noticeEmptyFirstSheetTitle",
  ...NAMED_NOTICES.map((notice) => notice.title),
  ...LEFT_OUT_NOTICES.map((notice) => notice.title),
  ...COLUMN_NOTICES.map((notice) => notice.title),
  ...AUDIO_NOTICES.map((notice) => notice.title),
  ...ARCHIVE_NOTICES.map((notice) => notice.title),
  ...VIDEO_NOTICES.map((notice) => notice.title),
  "noticeSheetChosenTitle",
  "noticeAudioTagsDroppedTitle",
  "noticeSlideBoxesTitle",
  "noticeModelPartsTitle",
  "noticeAudioFramesSkippedTitle",
  "noticeGifBytesSkippedTitle",
  "noticeAudioSameFormatTitle",
  "noticeMicroDvdBarTitle",
  "noticeCaptionConstructsTitle",
  "noticeCaptionTimingTitle",
  "noticeCaptionRoundedTitle",
  "noticeCaptionMarkupTitle",
  "noticeCaptionSbvTitle",
  ...Object.values(DIAGNOSTIC_TITLES),
];

export const NOTICE_BODY_KEYS: readonly TKey[] = [
  "noticeNotTableBody",
  "noticeOneColumnBody",
  "noticeSeparatorBody",
  "noticeEncodingBody",
  "noticeEncodingChoiceBody",
  "noticePdfReflowBody",
  "noticeScannedBody",
  "scannedBody",
  "scannedBodyPages",
  "scannedOutBody",
  "noticePlainTextBody",
  "noticeTransparencyBody",
  "transparencyMaybeBody",
  "changedPartialTransparencyBody",
  "noticeFramesBody",
  "noticeExcelRowsBody",
  "noticeReadAsTextRowBody",
  "noticeEmptyObjectsBody",
  "noticeColorProfileBody",
  "noticeSvgIgnoredBody",
  "noticeSvgRasterisedBody",
  "noticeColorModeBody",
  "noticeRawPreviewBody",
  "noticeRawColourBody",
  "noticeCameraDataBody",
  "noticeEmptyFirstSheetBody",
  ...NAMED_NOTICES.map((notice) => notice.body),
  ...LEFT_OUT_NOTICES.map((notice) => notice.body),
  ...COLUMN_NOTICES.map((notice) => notice.body),
  ...AUDIO_NOTICES.map((notice) => notice.body),
  ...ARCHIVE_NOTICES.map((notice) => notice.body),
  "noticeSheetChosenBody",
  "noticeAudioTagsDroppedBody",
  "noticeAudioFramesSkippedBody",
  "noticeGifBytesSkippedBody",
  "noticeAudioSameFormatBody",
  "noticeAudioSameFormatOther",
  "noticeMicroDvdBarBody",
  "noticeCaptionConstructsBody",
  "noticeCaptionTimingBody",
  "noticeCaptionRoundedBody",
  "noticeCaptionMarkupBody",
  "noticeCaptionWordTimeBody",
  "noticeCaptionSbvBody",
  "factJsonList",
  "factDeletedRecords",
];
