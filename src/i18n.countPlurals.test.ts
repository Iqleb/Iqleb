import { describe, expect, it } from "vitest";
import { MESSAGES, errorBody, makeTranslator, pluralForms, type Lang, type TKey } from "./i18n";
import { CHECKS, CODES } from "./testing/locales";

const COUNTS = [0, 1, 2, 3, 11, 100, 1000000];
const FORMS = (lang: Lang) => new Intl.PluralRules(lang).resolvedOptions().pluralCategories;

const byCount = (n: number) => ({ count: n });
const byTotal = (n: number) => ({ count: n, done: Math.min(n, 1), total: n });

const COUNTED: [TKey, (n: number) => Record<string, number>][] = [
  ["convertSheets", byCount],
  ["convertTables", byCount],
  ["convertFrames", byCount],
  ["convertFiles", byCount],
  ["sheetsConverted", byTotal],
  ["tablesConverted", byTotal],
  ["framesConverted", byTotal],
  ["pdfProgressReflowing", byTotal],
  ["pdfPagesWritten", byTotal],
  ["pdfPagesEstimate", (n) => ({ count: n, max: 5000 })],
  ["failedSuffix", byCount],
  ["cancelledSuffix", byCount],
  ["skippedSuffix", byCount],
  ["noticeDetailsMore", byCount],
  ["planFiles", byCount],
  ["planToConvert", byCount],
  ["planResults", byCount],
  ["planSkipped", byCount],
  ["planShowFiles", byCount],
  ["planHideFiles", byCount],
  ["planSetOnOwn", byCount],
  ["planMore", byCount],
  ["planNoticeSkipped", byCount],
  ["planNoticeOwn", byCount],
  ["planNoticeTruncated", (n) => ({ count: n, shown: 2000, total: n })],
  ["planConverting", byTotal],
  ["planKindProgress", (n) => ({ ...byTotal(n), target: 0 })],
  ["planConverted", byTotal],
  ["planStopped", byTotal],
  ["planWritten", byCount],
  ["planFailed", byCount],
  ["planNotStarted", byCount],
  ["planSelectedCount", byCount],
  ["planSaidSet", (n) => ({ count: n, format: 0 })],
  ["planSaidSkipped", byCount],
  ["planSaidFollow", byCount],
  ["planFailedHeading", byCount],
  ["planKindFailed", (n) => ({ count: n, done: 0, total: n })],
  ["planNoticeKept", byCount],
];

const BODY_KEYS: [TKey, Record<string, string>, Lang[]][] = [
  ["errorBodySheetIndexOutOfRange", { index: "9" }, CODES],
  ["errorBodyTableIndexOutOfRange", { index: "9" }, CODES],
  ["errorBodyFanoutOverCeilingFrame", { path: "a.tif", ceiling: "4000" }, ["ar"]],
  ["errorBodyFanoutOverCeilingSlide", { path: "a.pptx", ceiling: "5000" }, ["ar"]],
  ["errorBodyFanoutOverCeilingMember", { path: "a.ttc", ceiling: "256" }, ["ar"]],
  ["errorBodyFanoutOverCeilingTable", { path: "a.db", ceiling: "4000" }, ["ar"]],
];

const ALLOWED_FIXED = new Set<TKey>([
  "queueCount", "noticesTokenMany", "changedTokenMany", "statusPartly", "showAllNotices", "noticeExcelRowsBody",
  "errorBodyFrameIndexOutOfRange", "errorBodyFrameIndexOutOfRangeOne",
  "errorBodyPageIndexOutOfRange", "errorBodyPageIndexOutOfRangeOne", "errorBodyFanoutTruncated",
  "errorBodyFanoutOverCeilingFrame", "errorBodyFanoutOverCeilingSlide", "errorBodyFanoutOverCeilingMember", "errorBodyFanoutOverCeilingPage",
  "errorBodyFanoutOverCeilingSheet", "errorBodyFanoutOverCeilingTable",
  "reasonPdfAnnotationTextRepairedOnPages", "reasonPdfXobjectsOmittedOnPage", "reasonPdfXobjectsOmittedOnPages",
  "reasonPdfFormImagesOmittedOnPage", "reasonPdfFormImagesOmittedOnPages", "reasonPdfInvisibleTextOmittedOnPages",
  "reasonPdfInvisibleTextKeptOnPages",
  "reasonHtmlAttributeDropped", "reasonHtmlEmbeddedContentRemoved", "reasonHtmlEquationLinear", "reasonHtmlEventAttributeRemoved",
  "reasonHtmlFormFlattened", "reasonHtmlImageDropped", "reasonHtmlInvalidBytesReplaced", "reasonHtmlLinkNotInert",
  "reasonHtmlNestedTableFlattened", "reasonHtmlScriptRemoved", "reasonHtmlStyleRemoved", "reasonHtmlTableMergedCells",
  "reasonHtmlTemplateRemoved",
  "reasonMarkupBlockFlattened", "reasonMarkupCodeBlockNormalized", "reasonMarkupConditionalDropped", "reasonMarkupDefinitionDropped", "reasonMarkupHeadingLevelClamped", "reasonMarkupImageReferenced", "reasonMarkupIncludeDropped", "reasonMarkupLinkUnsafe", "reasonMarkupMacroDropped", "reasonMarkupRawDropped", "reasonMarkupReferenceLiteral", "reasonMarkupScriptFormattingPlain", "reasonMarkupSourceKept", "reasonMarkupTableSimplified", "reasonMarkupThematicBreakOmitted",
  "reasonEpubBlockQuoteFlattened", "reasonEpubEmbeddedObjectOmitted", "reasonEpubFormOmitted", "reasonEpubImageFormatOmitted", "reasonEpubImageInCellOmitted", "reasonEpubImageMissing", "reasonEpubImageTooLargeOmitted", "reasonEpubLinkUnsafeOmitted", "reasonEpubMathOmitted", "reasonEpubMediaOmitted", "reasonEpubNestedTableFlattened", "reasonEpubRemoteImageOmitted", "reasonEpubRemoteResourceIgnored", "reasonEpubScriptOmitted", "reasonEpubSpineItemSkipped", "reasonEpubStyleOmitted", "reasonEpubSvgOmitted", "reasonEpubTableSpanFlattened", "reasonEpubTextFormattingPlain",
  "reasonMailAttachmentsListed", "reasonMailEncodingUnknown", "reasonMailEndsEarly", "reasonMailHeaderMalformed", "reasonMailInlineImagesCounted", "reasonMailInvalidBytesReplaced", "reasonMailMessageUnreadable",
  "reasonHtmlWriteControlRemoved", "reasonHtmlWriteImageEmpty", "reasonHtmlWriteImageMismatched", "reasonHtmlWriteImageOmitted", "reasonHtmlWriteImageTransformOmitted",
  "reasonHtmlWriteInlineImageOmitted", "reasonHtmlWriteLinkInert", "reasonHtmlWriteListMarkerChanged", "reasonHtmlWriteTextStyleOmitted",
  "reasonEpubWriteControlRemoved", "reasonEpubWriteImageEmpty", "reasonEpubWriteImageMismatched", "reasonEpubWriteImageOmitted", "reasonEpubWriteImageTransformOmitted",
  "reasonEpubWriteInlineImageOmitted", "reasonEpubWriteLinkInert", "reasonEpubWriteListMarkerChanged", "reasonEpubWriteTextStyleOmitted",
  "reasonContentLeftOut",
  ...CHECKS.en.fixedCount,
] as TKey[]);

function body(lang: Lang, key: TKey, fields: Record<string, string>, count: number): string {
  const kind = key.startsWith("errorBodyFanout") ? "fanout-over-ceiling" : key.includes("Sheet") ? "sheet-index-out-of-range" : "table-index-out-of-range";
  const unit = key.endsWith("Frame") ? "frame" : "table";
  return errorBody(makeTranslator(lang), { kind, message: "raw", fields: { ...fields, unit, count: String(count) } });
}

describe("count messages use plural forms", () => {
  for (const lang of Object.keys(MESSAGES) as Lang[]) {
    const t = makeTranslator(lang);

    it(`${lang} gives every counted message the categories its language uses`, () => {
      for (const [key] of COUNTED) {
        if (CHECKS[lang].fixedCount.includes(key)) continue;
        const forms = pluralForms(MESSAGES[lang][key]);
        expect(forms, `${lang}.${key}`).not.toBeNull();
        expect([...forms!.keys()].sort(), `${lang}.${key}`).toEqual([...FORMS(lang)].sort());
      }
    });

    it(`${lang} renders every counted message for each count without leftovers`, () => {
      for (const [key, params] of COUNTED) {
        for (const n of COUNTS) {
          const text = t(key, params(n));
          expect(text, `${lang}.${key} ${n}`).not.toMatch(/[{}|]|\b(zero|one|two|few|many|other) /);
          expect(text.length).toBeGreaterThan(0);
        }
      }
    });

    it(`${lang} renders the bodies that carry a count for each count`, () => {
      for (const [key, fields, langs] of BODY_KEYS) {
        if (!langs.includes(lang)) continue;
        for (const n of COUNTS) {
          const text = body(lang, key, fields, n);
          expect(text, `${lang}.${key} ${n}`).not.toMatch(/[{}|]|\b(zero|one|two|few|many|other) /);
          expect(text).not.toBe("raw");
        }
      }
    });
  }

  it("lists every fixed-text message with a count placeholder on the allow-list", () => {
    const offenders = (Object.keys(MESSAGES.en) as TKey[]).filter(
      (key) => /\{(count|done|total)\}/.test(MESSAGES.en[key]) && !pluralForms(MESSAGES.en[key]) && !ALLOWED_FIXED.has(key),
    );
    expect(offenders).toEqual([]);
  });

  it("needs plural forms in Arabic for the bodies that name a count", () => {
    for (const [key] of [...BODY_KEYS, ["errorBodyFanoutTruncated"]] as [TKey][]) {
      expect(pluralForms(MESSAGES.ar[key]), key).not.toBeNull();
    }
  });

  it("keeps Spanish and French nouns and participles in agreement", () => {
    const es = makeTranslator("es");
    const fr = makeTranslator("fr");
    expect(es("failedSuffix", { count: 1 })).toBe("1 fallido");
    expect(es("failedSuffix", { count: 3 })).toBe("3 fallidos");
    expect(es("sheetsConverted", { count: 5, done: 1, total: 5 })).toBe("Se convirtieron 1 de 5 hojas");
    expect(fr("failedSuffix", { count: 0 })).toBe("0 échoué");
    expect(fr("failedSuffix", { count: 1 })).toBe("1 échoué");
    expect(fr("failedSuffix", { count: 2 })).toBe("2 échoués");
    expect(fr("skippedSuffix", { count: 1 })).toBe("1 ignorée");
    expect(fr("sheetsConverted", { count: 5, done: 1, total: 5 })).toBe("1 sur 5 feuilles converties");
    expect(fr("sheetsConverted", { count: 1, done: 0, total: 1 })).toBe("0 sur 1 feuille convertie");
    expect(fr("convertFiles", { count: 1 })).toBe("Convertir 1 fichier");
  });

  it("links millions with de in Spanish and French", () => {
    const es = makeTranslator("es");
    const fr = makeTranslator("fr");
    expect(es("convertFiles", { count: 1000000 })).toMatch(/ de archivos$/);
    expect(es("sheetsConverted", { count: 1000000, done: 1, total: 1000000 })).toMatch(/ de hojas$/);
    expect(fr("convertFiles", { count: 1000000 })).toMatch(/ de fichiers$/);
    expect(fr("sheetsConverted", { count: 1000000, done: 1, total: 1000000 })).toMatch(/ de feuilles converties$/);
  });

  it.each(["es", "fr", "it", "pt-BR"])("says in %s of a million what it says of two, only with de", (lang) => {
    const withoutDe = (form: string | undefined) => form?.replace(/\} (de |d[’'])/g, "} ");
    for (const [key, text] of Object.entries(MESSAGES[lang])) {
      const forms = pluralForms(text);
      expect(withoutDe(forms?.get("many")), key).toBe(withoutDe(forms?.get("other")));
    }
  });

  it("picks the Arabic noun form for the number", () => {
    const ar = makeTranslator("ar");
    expect(ar("convertSheets", { count: 2 })).toBe("حوّل ورقتين");
    expect(ar("convertSheets", { count: 3 })).toBe("حوّل 3 أوراق");
    expect(ar("convertSheets", { count: 11 })).toBe("حوّل 11 ورقة");
    expect(ar("convertSheets", { count: 100 })).toBe("حوّل 100 ورقة");
    expect(ar("convertFrames", { count: 2 })).toBe("حوّل إطارين");
    expect(ar("convertFrames", { count: 3 })).toBe("حوّل 3 إطارات");
    expect(ar("convertFrames", { count: 11 })).toBe("حوّل 11 إطارًا");
    expect(ar("convertFrames", { count: 100 })).toBe("حوّل 100 إطار");
    expect(ar("convertFiles", { count: 3 })).toBe("حوّل 3 ملفات");
    expect(ar("sheetsConverted", { count: 5, done: 3, total: 5 })).toBe("تم تحويل 3 من 5 أوراق");
    expect(ar("sheetsConverted", { count: 1, done: 1, total: 1 })).toBe("تم تحويل 1 من ورقة واحدة");
  });

  it("picks the English noun form", () => {
    const en = makeTranslator("en");
    expect(en("convertFiles", { count: 1 })).toBe("Convert 1 file");
    expect(en("convertFiles", { count: 2 })).toBe("Convert 2 files");
    expect(en("sheetsConverted", { count: 1, done: 1, total: 1 })).toBe("1 of 1 sheet converted");
    expect(en("sheetsConverted", { count: 2, done: 1, total: 2 })).toBe("1 of 2 sheets converted");
  });

  it("agrees large Arabic counts in the fan-out and index bodies", () => {
    const frame = (count: number) => body("ar", "errorBodyFanoutOverCeilingFrame", { path: "a.tif", ceiling: "4000" }, count);
    expect(frame(5000)).toContain("5000 إطار ");
    expect(frame(11)).toContain("11 إطارًا");
    expect(frame(3)).toContain("3 إطارات");
    const sheets = (count: number) => body("ar", "errorBodySheetIndexOutOfRange", { index: "9" }, count);
    expect(sheets(1)).toContain("ورقة واحدة");
    expect(sheets(3)).toContain("3 أوراق");
    expect(body("en", "errorBodySheetIndexOutOfRange", { index: "9" }, 1)).toContain("has 1 sheet.");
    expect(body("es", "errorBodyTableIndexOutOfRange", { index: "9" }, 1)).toContain("tiene 1 tabla.");
  });

  it("agrees the Arabic folder-size body with the file total", () => {
    const text = (total: number) =>
      errorBody(makeTranslator("ar"), { kind: "fanout-truncated", message: "raw", fields: { dir: "d", total: String(total), cap: "2000" } });
    expect(text(2500)).toContain("2500 ملف مدعوم");
    expect(text(11)).toContain("11 ملفًا مدعومًا");
    expect(text(5)).toContain("5 ملفات مدعومة");
  });
});
