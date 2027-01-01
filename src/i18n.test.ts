import { describe, expect, it } from "vitest";
import {
  errorBody,
  errorTitle,
  isCancellation,
  isLang,
  LANGS,
  makeTranslator,
  MESSAGES,
  pluralForms,
  toAppError,
  type Lang,
  type TKey,
} from "./i18n";
import { LANGUAGES } from "./locales";
import { ERROR_KINDS } from "./ipc.generated";
import { ROW_GROUP_SIZE_MAX, ROW_GROUP_SIZE_MIN } from "./formats";
import { CODES, TRANSLATED } from "./testing/locales";

function grouped(lang: Lang, value: number): string {
  return new Intl.NumberFormat(LANGUAGES[lang].numberTag).format(value);
}

const sourceKeys = Object.keys(MESSAGES.en) as TKey[];
const translatedLanguages = (Object.keys(MESSAGES) as Lang[]).filter(
  (lang) => lang !== "en",
);

function placeholderNames(template: string): string[] {
  return [...new Set([...template.matchAll(/\{(\w+)\}/g)].map((match) => match[1]))].sort();
}

describe("i18n key completeness", () => {
  it("keeps the language registry and message tables in agreement", () => {
    expect(LANGS.map(({ code }) => code).sort()).toEqual(
      (Object.keys(MESSAGES) as Lang[]).sort(),
    );
    for (const { code } of LANGS) expect(isLang(code)).toBe(true);
    expect(isLang("not-a-language")).toBe(false);
  });

  for (const lang of translatedLanguages) {
    it(`${lang} has exactly the English key set`, () => {
      expect(Object.keys(MESSAGES[lang]).sort()).toEqual([...sourceKeys].sort());
    });

    it(`${lang} preserves every English template placeholder`, () => {
      for (const key of sourceKeys) {
        const translation = MESSAGES[lang][key];
        expect(translation, `${lang}.${key} is missing`).toBeDefined();
        if (translation === undefined) continue;
        const english = pluralForms(MESSAGES.en[key]);
        if (english) {
          const allowed = placeholderNames(english.get("other")!);
          const forms = pluralForms(translation);
          expect(forms, `${lang}.${key} lost its plural forms`).not.toBeNull();
          expect(placeholderNames(forms!.get("other") ?? ""), `${lang}.${key} other form`).toEqual(allowed);
          for (const form of forms!.values()) {
            for (const name of placeholderNames(form)) expect(allowed).toContain(name);
          }
          continue;
        }
        expect(
          placeholderNames(translation),
          `${lang}.${key} changed its placeholders`,
        ).toEqual(placeholderNames(MESSAGES.en[key]));
      }
    });
  }

  for (const lang of Object.keys(MESSAGES) as Lang[]) {
    it(`${lang} gives every count message each plural form its language uses`, () => {
      const needed = new Intl.PluralRules(lang).resolvedOptions().pluralCategories;
      for (const key of sourceKeys) {
        if (!pluralForms(MESSAGES.en[key])) continue;
        const forms = pluralForms(MESSAGES[lang][key])!;
        expect([...forms.keys()].sort(), `${lang}.${key}`).toEqual([...needed].sort());
      }
    });
  }

  it("picks the plural form for the count and formats the number", () => {
    expect(makeTranslator("en")("columnCount", { count: 1 })).toBe("1 column");
    expect(makeTranslator("en")("columnCount", { count: 1204 })).toBe("1,204 columns");
    expect(makeTranslator("ar")("columnCount", { count: 2 })).toBe("عمودان");
    expect(makeTranslator("ar")("columnCount", { count: 5 })).toBe("5 أعمدة");
  });

  it("localizes the binary taxonomy label", () => {
    expect(makeTranslator("en")("columnTypeBinary")).toBe("Binary");
    expect(makeTranslator("ar")("columnTypeBinary")).toBe("بيانات ثنائية");
  });

  it("keeps the first image page zero-based in every locale", () => {
    for (const { code } of LANGS) {
      const guidance = MESSAGES[code].errorBodyInvalidPageSelector;
      expect(guidance, code).toContain("--page 0");
      expect(guidance, code).not.toContain("--page 1");
    }
  });
});

const INTERNAL_FALLBACK_KINDS = [
  "conversion-running",
  "forbidden",
  "internal",
  "invalid-image-quality",
  "invalid-line-ending",
  "invalid-operation",
  "invalid-output-delimiter",
  "invalid-png-preset",
  "not-yet-supported",
  "operation-in-progress",
  "unsupported-output-delimiter",
  "unsupported-streaming-output",
];

describe("error kind coverage", () => {
  it("titles every backend error kind except the pinned internal fallbacks", () => {
    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const fallbacks = ERROR_KINDS.filter(
        (kind) => errorTitle(t, kind) === t("errorInternal"),
      );
      expect(fallbacks, code).toEqual(INTERNAL_FALLBACK_KINDS);
    }
  });
});

describe("localized numbers", () => {
  it("formats plural counts with the separators of the selected language", () => {
    for (const lang of CODES) {
      const t = makeTranslator(lang);
      expect(t("rowCount", { count: 1234567 }), lang).toContain(grouped(lang, 1234567));
      expect(t("columnCount", { count: 1204 }), lang).toContain(grouped(lang, 1204));
    }
    expect(makeTranslator("fr")("columnCount", { count: 1204 })).toBe("1\u202f204 colonnes");
    expect(makeTranslator("es")("rowCount", { count: 1234567 })).toBe("1.234.567 filas");
    expect(makeTranslator("es")("columnCount", { count: 1204 })).toBe("1204 columnas");
    expect(makeTranslator("ar")("columnCount", { count: 1204 })).toMatch(/^1\D204 /);
  });

  it("formats every numeric parameter, so no call site interpolates a raw large number", () => {
    for (const lang of CODES) {
      const t = makeTranslator(lang);
      const hint = t("rowGroupSize", { min: ROW_GROUP_SIZE_MIN, max: ROW_GROUP_SIZE_MAX });
      expect(hint, lang).toContain(grouped(lang, ROW_GROUP_SIZE_MAX));
      expect(hint, lang).not.toContain(String(ROW_GROUP_SIZE_MAX));
      expect(t("queueCount", { done: 1204, total: 2000 }), lang).toContain(grouped(lang, 1204));
    }
    expect(makeTranslator("en")("rowGroupSize", { min: 1024, max: 10000000 })).toBe("Row group size (1,024–10,000,000)");
  });

  it("formats the Excel row limit body in every language", () => {
    for (const lang of CODES) {
      const body = errorBody(makeTranslator(lang), {
        kind: "excel-row-limit",
        message: "unused",
        fields: { rows: "2000000", atLeast: "true" },
      });
      expect(body, lang).toContain(grouped(lang, 2000000));
      expect(body, lang).not.toContain("{");
    }
  });

  it("exposes the language it formats for", () => {
    expect(makeTranslator("fr").lang).toBe("fr");
  });
});

describe("localized error details", () => {
  it("localizes an invalid --page value without blaming the file", () => {
    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const error = {
        kind: "invalid-page-selector",
        message: "'abc' is not a valid frame number",
        fields: { given: "abc" },
      };
      const body = errorBody(t, error);

      expect(errorTitle(t, error.kind), code).toBe(
        MESSAGES[code].errorInvalidPageSelector,
      );
      expect(errorTitle(t, error.kind), code).not.toBe(t("errorInternal"));
      expect(body, code).toContain("abc");
      expect(body, code).not.toContain("{");
      if (code === "en") expect(body).not.toContain("isn’t valid");
    }
  });

  it("localizes zero-based image indices as frames or TIFF pages", () => {
    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const frameError = {
        kind: "frame-index-out-of-range",
        message: "Frame index 7 is out of range — 'anim.gif' has 3 frames.",
        fields: { path: "anim.gif", index: "7", count: "3", unit: "frame" },
      };
      const pageError = {
        kind: "frame-index-out-of-range",
        message: "Page index 7 is out of range — 'scan.tiff' has 3 pages.",
        fields: { path: "scan.tiff", index: "7", count: "3", unit: "page" },
      };
      const frameBody = errorBody(t, frameError);
      const pageBody = errorBody(t, pageError);

      expect(errorTitle(t, frameError.kind)).toBe(
        MESSAGES[code].errorFrameIndexOutOfRange,
      );
      for (const value of ["anim.gif", "7", "3"]) {
        expect(frameBody, `${code}: ${value}`).toContain(value);
      }
      for (const value of ["scan.tiff", "7", "3"]) {
        expect(pageBody, `${code}: ${value}`).toContain(value);
      }
      expect(frameBody, code).not.toContain("{");
      expect(pageBody, code).not.toContain("{");
      expect(frameBody, code).not.toBe(pageBody);

      if (code === "en") {
        expect(frameBody).toBe(
          "Frame index 7 is out of range — 'anim.gif' has 3 frames.",
        );
        expect(pageBody).toBe(
          "Page index 7 is out of range — 'scan.tiff' has 3 pages.",
        );
      } else {
        expect(frameBody, code).not.toBe(frameError.message);
        expect(pageBody, code).not.toBe(pageError.message);
      }
    }
  });

  it("points a delimited non-UTF-8 input at the Text encoding option in every language", () => {
    const error = {
      kind: "invalid-data",
      message: "'in.csv' isn't valid",
      fields: {
        path: "in.csv",
        expected: "UTF-8 text",
        expectedTag: "name",
        detail: "the file is in an encoding other than UTF-8",
        detailTag: "not-utf8-delimited",
        encoding: "other",
        line: "2",
        byte: "0xEB",
      },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const body = errorBody(t, error);
      for (const value of ["0xEB", "2", "UTF-8", "Windows-1252", t("inputEncoding")]) {
        expect(body, `${code}: ${value}`).toContain(value);
      }
      expect(body, code).not.toContain("{");
      expect(body, code).not.toContain("not-utf8-delimited");
      expect(body, code).not.toContain("--input-encoding");
    }
  });

  it("names the size and limit of an oversize Avro block in every language and falls back without a size", () => {
    const error = (fields: Record<string, string>) => ({
      kind: "read-failed",
      message: "'in.avro' couldn't be read",
      fields: {
        path: "in.avro",
        detail: "an Avro data block or value is too large",
        detailTag: "avro-allocation-limit",
        limit: "64 MiB",
        ...fields,
      },
    });

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const sized = errorBody(t, error({ size: "95.8 MiB" }));
      for (const value of ["95.8 MiB", "64 MiB", "sync_interval"]) {
        expect(sized, `${code}: ${value}`).toContain(value);
      }
      const unsized = errorBody(t, error({}));
      for (const value of ["64 MiB", "sync_interval"]) {
        expect(unsized, `${code}: ${value}`).toContain(value);
      }
      for (const body of [sized, unsized]) {
        expect(body, code).not.toContain("{");
        expect(body, code).not.toContain("avro-allocation-limit");
        expect(body, code).not.toContain("apache_avro");
      }
    }
  });

  it("names the size and limit of an oversize Avro value in every language without block advice", () => {
    const error = {
      kind: "read-failed",
      message: "'in.avro' couldn't be read",
      fields: {
        path: "in.avro",
        detail: "one Avro value is too large",
        detailTag: "avro-value-over-limit",
        size: "70.0 MiB",
        limit: "64 MiB",
      },
    };

    for (const { code } of LANGS) {
      const body = errorBody(makeTranslator(code), error);
      for (const value of ["70.0 MiB", "64 MiB"]) {
        expect(body, `${code}: ${value}`).toContain(value);
      }
      expect(body, code).not.toContain("{");
      expect(body, code).not.toContain("avro-value-over-limit");
      expect(body, code).not.toContain("sync_interval");
    }
  });

  it("names the count, the ceiling and the part of a refused fan-out in every language", () => {
    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const bodies = ["frame", "page", "sheet", "table"].map((unit) =>
        errorBody(t, {
          kind: "fanout-over-ceiling",
          message: "english fallback",
          fields: { path: "in.gif", count: "12000", ceiling: "10000", unit },
        }),
      );
      expect(new Set(bodies).size, code).toBe(4);
      for (const body of bodies) {
        for (const value of ["in.gif", "12000", "10000"]) {
          expect(body, `${code}: ${value}`).toContain(value);
        }
        expect(body, code).not.toContain("{");
        expect(body, code).not.toBe("english fallback");
      }
      expect(errorTitle(t, "fanout-over-ceiling"), code).not.toBe(errorTitle(t, "internal"));
    }
  });

  it("names the declared size, the limit and the way forward of a refused decoder memory limit in every language", () => {
    const base = {
      kind: "needs-memory",
      message: "'in.csv.xz' needs more memory to convert than is safe to use",
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const declared = errorBody(t, {
        ...base,
        fields: {
          path: "in.csv.xz",
          detail: "it needs a 128 MiB xz dictionary",
          detailTag: "decoder-memory-limit",
          codec: "xz",
          declared: "128 MiB",
          limit: "96 MiB",
        },
      });
      for (const value of ["128 MiB", "96 MiB", "xz --lzma2=dict=64MiB"]) {
        expect(declared, `${code}: ${value}`).toContain(value);
      }
      const unknown = errorBody(t, {
        ...base,
        fields: {
          path: "in.csv.zst",
          detail: "it needs a larger zstd window",
          detailTag: "decoder-memory-limit",
          codec: "zstd",
          limit: "128 MiB",
        },
      });
      for (const value of ["128 MiB", "zstd --long=27"]) {
        expect(unknown, `${code}: ${value}`).toContain(value);
      }
      for (const body of [declared, unknown]) {
        expect(body, code).not.toContain("{");
        expect(body, code).not.toContain("decoder-memory-limit");
      }
    }
  });

  it("localizes a non-UTF-8 input in every language and falls back without a byte", () => {
    const error = {
      kind: "invalid-data",
      message:
        "'in.csv' isn't valid — expected UTF-8 text: the file is in an encoding other than UTF-8 (invalid byte 0xEB on line 2) — Iqleb reads UTF-8 only; re-save the file as UTF-8 and try again",
      fields: {
        path: "in.csv",
        expected: "UTF-8 text",
        expectedTag: "name",
        detail: "the file is in an encoding other than UTF-8",
        detailTag: "not-utf8",
        encoding: "other",
        line: "2",
        byte: "0xEB",
      },
    };
    const { byte: _byte, ...fieldsWithoutByte } = error.fields;
    const bytesUnknown = { ...error, fields: fieldsWithoutByte };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const body = errorBody(t, error);
      for (const value of ["0xEB", "2", "UTF-8"]) {
        expect(body, `${code}: ${value}`).toContain(value);
      }
      expect(body, code).not.toContain("{");
      expect(body, code).not.toContain("not-utf8");
      if (code !== "en") {
        expect(body, code).not.toBe(error.message);
      }
      expect(errorBody(t, bytesUnknown), code).not.toBe(error.message);
    }
    for (const encoding of ["utf-16le", "utf-16be", "utf-32le", "utf-32be"]) {
      const body = errorBody(makeTranslator("en"), {
        ...error,
        fields: { ...error.fields, encoding },
      });
      expect(body).toContain(encoding.toUpperCase());
    }
  });

  it("says once in every language that a text is in another encoding, as a whole sentence that names what to do", () => {
    const said = (fields: Record<string, string>) => ({
      kind: "invalid-data",
      message: "ENGINE-ENGLISH-FALLBACK",
      fields: { path: "in.csv", expected: "UTF-8 text", expectedTag: "name", detail: "x", detailTag: "not-utf8-delimited", line: "2", byte: "0xE9", ...fields },
    });
    const variants: Record<string, string>[] = [{}, { legacy: "non-latin" }, { legacy: "double-byte" }, { detailTag: "not-utf8", encoding: "utf-16le" }, { detailTag: "not-utf8", encoding: "other", path: "in.json" }];

    expect(errorBody(makeTranslator("en"), said({}))).toBe(
      "The file is in an encoding other than UTF-8 (invalid byte 0xE9 on line 2) — if its text is Western European, choose Windows-1252, if it is Central European, Windows-1250, or if it is Turkish, Windows-1254 under Text encoding in Inspect; otherwise re-save the file as UTF-8 and try again.",
    );
    for (const { code } of LANGS) {
      for (const fields of variants) {
        const body = errorBody(makeTranslator(code), said(fields));
        expect(body, code).toMatch(/^\p{Lu}|^\p{Lo}/u);
        expect(body, code).toMatch(/[^.。][.。]$/);
        expect(body, code).not.toContain(MESSAGES[code].errorBodyInvalidData.split("{path}")[1].split("{")[0].trim());
        expect(body, code).not.toMatch(/in\.csv|in\.json/);
      }
    }
  });

  it("points an unmarked UTF-16 text table at Text encoding in every language, and a JSON file at re-saving", () => {
    const error = (path: string) => ({
      kind: "invalid-data",
      message: "ENGINE-ENGLISH-FALLBACK",
      fields: {
        path,
        expected: "UTF-8 text",
        expectedTag: "name",
        detail: "the file is in UTF-16LE with no byte order mark",
        detailTag: "not-utf8",
        encoding: "utf-16le",
        line: "1",
        byte: "0x00",
      },
    });

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      for (const path of ["in.csv", "in.fwf", "in.dat"]) {
        const body = errorBody(t, error(path));
        for (const value of ["UTF-16LE", "0x00", t("inputEncoding")]) {
          expect(body, `${code}, ${path}: ${value}`).toContain(value);
        }
        expect(body, code).not.toContain("{");
      }
      expect(errorBody(t, error("in.json")), code).not.toContain(t("inputEncoding"));
    }
  });

  it("localizes encoding faults and conflicts in every language", () => {
    const fault = {
      kind: "invalid-data",
      message: "'in.csv' isn't valid — expected Windows-1252 text: the file is not valid Windows-1252 text",
      fields: {
        path: "in.csv",
        expected: "Windows-1252 text",
        expectedTag: "name",
        detail: "the file is not valid Windows-1252 text",
        detailTag: "invalid-encoded-text",
        encoding: "Windows-1252",
        line: "3",
        offset: "19",
        byte: "0x81",
      },
    };
    const { byte: _byte, ...withoutByte } = fault.fields;
    const conflict = {
      kind: "invalid-data",
      message: "'in.csv' isn't valid — expected UTF-8 text: the file starts with a UTF-16LE byte order mark",
      fields: {
        path: "in.csv",
        expected: "UTF-8 text",
        expectedTag: "name",
        detail: "the file starts with a UTF-16LE byte order mark",
        detailTag: "encoding-conflict",
        declared: "UTF-8",
        found: "UTF-16LE",
      },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      for (const value of ["in.csv", "Windows-1252", "0x81", "19", "3"]) {
        expect(errorBody(t, fault), `${code}: ${value}`).toContain(value);
      }
      const noByte = errorBody(t, { ...fault, fields: withoutByte });
      expect(noByte, code).not.toContain("{");
      expect(noByte, code).not.toContain("0x81");
      expect(errorBody(t, fault), code).not.toContain("{");
      const body = errorBody(t, conflict);
      for (const value of ["in.csv", "UTF-8", "UTF-16LE"]) {
        expect(body, `${code}: ${value}`).toContain(value);
      }
      expect(body, code).not.toContain("{");
      if (code !== "en") {
        expect(body, code).not.toBe(conflict.message);
        expect(errorBody(t, fault), code).not.toBe(fault.message);
      }
    }
  });

  it("uses singular image-unit wording and falls back for unknown units", () => {
    const t = makeTranslator("en");
    const singular = {
      kind: "frame-index-out-of-range",
      message: "Frame index 1 is out of range — 'photo.png' has 1 frame.",
      fields: { path: "photo.png", index: "1", count: "1", unit: "frame" },
    };
    const unknown = {
      ...singular,
      fields: { ...singular.fields, unit: "future-unit" },
    };
    const missing = {
      ...singular,
      fields: { path: "photo.png", index: "1", count: "1" },
    };

    expect(errorBody(t, singular)).toBe(singular.message);
    expect(errorBody(t, unknown)).toBe(unknown.message);
    expect(errorBody(t, missing)).toBe(missing.message);
  });

  it("localizes an unrepresentable temporal value with source and column context", () => {
    const error = {
      kind: "temporal-out-of-range",
      message:
        "Non-null Date32 value 2147483647 in column 'payload.when' of 'input.arrow' is outside Iqleb's supported calendar range.",
      fields: {
        path: "input.arrow",
        column: "payload.when",
        datatype: "Date32",
        value: "2147483647",
      },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind)).not.toBe(t("errorInternal"));
      const body = errorBody(t, error);
      for (const context of ["input.arrow", "payload.when", "Date32", "2147483647"]) {
        expect(body, `${code}: ${context}`).toContain(context);
      }
    }
  });

  it("localizes a date outside Excel's range with its column, value, and the range", () => {
    const error = {
      kind: "excel-date-out-of-range",
      message:
        "Excel format supports dates from 1900-01-01 through 9999-12-31; column 'born' of 'people.parquet' contains 1850-01-01. Convert to CSV or JSONL instead.",
      fields: {
        path: "people.parquet",
        column: "born",
        value: "1850-01-01",
      },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind)).not.toBe(t("errorInternal"));
      const body = errorBody(t, error);
      for (const context of [
        "people.parquet",
        "born",
        "1850-01-01",
        "1900-01-01",
        "9999-12-31",
        "JSONL",
      ]) {
        expect(body, `${code}: ${context}`).toContain(context);
      }
    }
    expect(errorBody(makeTranslator("en"), error)).toBe(error.message);
  });

  it("advises only Parquet and Arrow IPC for a date beyond year 9999 or before year 0001", () => {
    for (const value of ["10183-09-21", "0000-12-31", "-0001-01-01"]) {
      const error = {
        kind: "excel-date-out-of-range",
        message: "",
        fields: { path: "d.csv", column: "d", value },
      };
      for (const { code } of LANGS) {
        const body = errorBody(makeTranslator(code), error);
        for (const context of ["d.csv", value, "Parquet", "Arrow IPC"]) {
          expect(body, `${code}: ${context}`).toContain(context);
        }
        expect(body, code).not.toContain("JSONL");
      }
    }
  });

  it("states a time of day and leaves the input's own format out of the advice", () => {
    const error = (path: string, value: string) => ({
      kind: "excel-date-out-of-range",
      message: "",
      fields: { path, column: "t", value },
    });
    const english = (path: string, value: string) => errorBody(makeTranslator("en"), error(path, value));
    expect(english("p.parquet", "1899-12-31T10:10:10")).toBe(
      "Excel format supports dates from 1900-01-01 through 9999-12-31, not a time of day alone; column 't' of 'p.parquet' contains 1899-12-31T10:10:10, a time of day. Convert to CSV or JSONL instead.",
    );
    expect(english("p.csv", "1899-12-31")).toBe(
      "Excel format supports dates from 1900-01-01 through 9999-12-31; column 't' of 'p.csv' contains 1899-12-31. Convert to JSONL or Parquet instead.",
    );
    expect(english("p.arrow", "10183-09-21")).toBe(
      "Excel format supports dates from 1900-01-01 through 9999-12-31; column 't' of 'p.arrow' contains 10183-09-21. Convert to Parquet instead.",
    );
    for (const lang of TRANSLATED) {
      const shown = errorBody(makeTranslator(lang), error("p.parquet", "1899-12-31T10:10:10")).replace(/\p{Cf}/gu, "");
      expect(shown, lang).toContain("1899-12-31T10:10:10");
      expect(shown, lang).toContain("CSV");
      expect(shown, lang).toContain("JSONL");
      expect(shown, lang).not.toContain("Parquet");
      expect(shown, lang).not.toMatch(/time of day|\{/);
    }
  });

  it("localizes a comment in JSON for each comment kind in every locale", () => {
    const shown = (lang: Lang, kind: string) =>
      errorBody(makeTranslator(lang), {
        kind: "invalid-data",
        message: "ENGINE",
        fields: { path: "a.json", expected: "JSON", expectedTag: "name", detailTag: "json-comment", detail: "x", kind, line: "3", col: "9" },
      });
    expect(shown("en", "block")).toContain("JSON has no comments; remove the `/* */` comment at line 3, col 9");
    expect(shown("en", "line")).toContain("JSON has no comments; remove the `//` comment at line 3, col 9");
    expect(shown("es", "block")).toContain("elimina el comentario `/* */` en la línea 3, columna 9");
    expect(shown("fr", "line")).toContain("supprimez le commentaire `//` à la ligne 3, colonne 9");
    expect(shown("ar", "block")).toContain("\u2066`/* */`\u2069");
    expect(shown("ar", "line")).toContain("\u2066`//`\u2069");
    for (const lang of TRANSLATED) {
      expect(shown(lang, "block"), lang).not.toContain("JSON has no comments");
      expect(shown(lang, "block")).not.toBe(shown(lang, "line"));
    }
  });

  it("localizes a JSON value cut short for each open value in every locale", () => {
    const shown = (lang: Lang, open: string) =>
      errorBody(makeTranslator(lang), {
        kind: "invalid-data",
        message: "ENGINE",
        fields: { path: "a.json", expected: "JSON", expectedTag: "name", detailTag: "json-cut-short", detail: "x", open, line: "3", col: "9" },
      });
    const english = {
      string: "a string is not closed before the end of the file at line 3, col 9",
      number: "a number is not finished before the end of the file at line 3, col 9",
      word: "a word such as true, false or null is not finished before the end of the file at line 3, col 9",
      colon: "a value is missing after the colon before the end of the file at line 3, col 9",
    };
    for (const [open, sentence] of Object.entries(english)) {
      expect(shown("en", open)).toContain(sentence);
      const seen = new Set<string>();
      for (const lang of TRANSLATED) {
        const text = shown(lang, open);
        expect(text, `${lang} ${open}`).not.toContain("not ");
        expect(text, `${lang} ${open}`).toContain("3");
        expect(text, `${lang} ${open}`).not.toBe("ENGINE");
        seen.add(text);
      }
      expect(seen.size).toBe(TRANSLATED.length);
    }
    expect(shown("ar", "word")).toContain("\u2066true\u2069");
  });

  it("says the Parquet metadata ran out and the table needs at least that many chunks", () => {
    const fields = {
      path: "wide.csv",
      detail: "x",
      detailTag: "parquet-metadata-limit",
      columns: "300000",
      rowGroups: "83",
      chunks: "24900000",
      limitChunks: "81723",
    };
    const body = (lang: Lang) => errorBody(makeTranslator(lang), { kind: "needs-memory", message: "ENGINE", fields });
    expect(body("en")).toContain("the Parquet metadata ran out at 300000 columns across 83 row groups, 24900000 column chunks, and this table needs at least that many");
    expect(body("es")).toContain("se agotaron en 300000 columnas repartidas en 83 grupos de filas, 24900000 fragmentos de columna, y esta tabla necesita al menos esa cantidad");
    expect(body("fr")).toContain("ont atteint leur limite à 300000 colonnes réparties en 83 groupes de lignes, soit 24900000 segments de colonne, et cette table en nécessite au moins autant");
    expect(body("ar")).toContain("نفدت البيانات الوصفية");
    expect(body("ar")).toContain("على الأقل");
  });

  it("localizes the Excel column and cell length limits with their context", () => {
    const column = {
      kind: "excel-column-limit",
      message:
        "Excel format supports up to 16,384 columns; this file has 16385 columns. Convert to CSV, JSONL, or Parquet instead.",
      fields: { columns: "16385" },
    };
    const cell = {
      kind: "excel-cell-length",
      message:
        "Excel format supports up to 32,767 characters in a cell; column 'notes' of 'long.jsonl' holds 40000 characters in record 4. Shorten the value or convert to CSV, JSONL, or Parquet instead.",
      fields: { path: "long.jsonl", column: "notes", row: "4", length: "40000" },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      for (const [error, contexts] of [
        [column, ["16385"]],
        [cell, ["long.jsonl", "notes", "4", "40000"]],
      ] as const) {
        expect(errorTitle(t, error.kind)).not.toBe(t("errorInternal"));
        const body = errorBody(t, error);
        for (const context of contexts) {
          expect(body, `${code}: ${error.kind}: ${context}`).toContain(context);
        }
      }
    }
    expect(errorBody(makeTranslator("en"), column)).toBe(column.message);
    expect(errorBody(makeTranslator("en"), cell)).toBe(cell.message);
  });

  it("names the file line in the cell length body when the error carries one", () => {
    const fields = { path: "long.csv", column: "notes", row: "4", length: "40000" };
    const record = {
      kind: "excel-cell-length",
      message:
        "Excel format supports up to 32,767 characters in a cell; column 'notes' of 'long.csv' holds 40000 characters in record 4. Shorten the value or convert to CSV, JSONL, or Parquet instead.",
      fields,
    };
    const line = {
      kind: "excel-cell-length",
      message:
        "Excel format supports up to 32,767 characters in a cell; column 'notes' of 'long.csv' holds 40000 characters on line 6. Shorten the value or convert to CSV, JSONL, or Parquet instead.",
      fields: { ...fields, line: "6" },
    };

    expect(errorBody(makeTranslator("en"), record)).toBe(record.message);
    expect(errorBody(makeTranslator("en"), line)).toBe(line.message);
    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const lineBody = errorBody(t, line);
      const recordBody = errorBody(t, record);
      if (code !== "en") {
        expect(lineBody, code).not.toBe(line.message);
        expect(recordBody, code).not.toBe(record.message);
      }
      expect(lineBody, code).toMatch(/\b6\b/);
      expect(recordBody, code).toMatch(/\b4\b/);
      expect(recordBody, code).not.toMatch(/\b6\b/);
      expect(lineBody.replace(/\b6\b/, "4"), code).not.toBe(recordBody);
    }
  });

  it("names the column position and the start of its name for an over-long header name", () => {
    const header = {
      kind: "excel-cell-length",
      message:
        "Excel format supports up to 32,767 characters in a column name; column 2 of 'x.csv' (starting 'hhhh…') has 32,768. Shorten the name or convert to CSV, JSONL, or Parquet instead.",
      fields: { path: "x.csv", column: "hhhh…", position: "2", row: "0", length: "32768" },
    };
    const cell = { ...header, fields: { ...header.fields, row: "4" } };
    const headerOnLine = { ...header, fields: { ...header.fields, line: "1" } };

    expect(errorBody(makeTranslator("en"), header)).toBe(header.message);
    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const body = errorBody(t, header);
      if (code !== "en") expect(body, code).not.toBe(header.message);
      expect(body, code).toContain("x.csv");
      expect(body, code).toContain("hhhh…");
      expect(body, code).toMatch(/\b2\b/);
      expect(body, code).not.toMatch(/\b0\b/);
      expect(body, code).not.toBe(errorBody(t, cell).replace(/\b4\b/, "0"));
      expect(errorBody(t, cell), code).toMatch(/\b4\b/);
      expect(errorBody(t, headerOnLine), code).toBe(body);
    }
  });

  it("titles an over-long header name as a column name, not a cell", () => {
    const header = { path: "x.csv", column: "hhhh…", position: "2", row: "0", length: "32768" };
    const cell = { ...header, row: "4" };
    expect(errorTitle(makeTranslator("en"), "excel-cell-length", header)).toBe(
      "A column name is too long for Excel",
    );
    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const title = errorTitle(t, "excel-cell-length", header);
      expect(title, code).toBe(t("errorExcelColumnNameLength"));
      expect(title, code).not.toBe(t("errorExcelCellLength"));
      expect(errorTitle(t, "excel-cell-length", cell), code).toBe(t("errorExcelCellLength"));
      expect(errorTitle(t, "excel-cell-length", { ...header, line: "1" }), code).toBe(title);
      expect(errorTitle(t, "excel-cell-length"), code).toBe(t("errorExcelCellLength"));
    }
  });

  it("localizes the JSON and JSONL column limit with the column count", () => {
    const error = {
      kind: "json-field-limit",
      message:
        "JSON and JSONL output supports up to 4096 columns, the most Iqleb can read back; this file has 4097 columns. Convert to CSV, Parquet, or Arrow instead.",
      fields: { columns: "4097" },
    };
    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind)).not.toBe(t("errorInternal"));
      expect(errorBody(t, error), code).toContain("4097");
    }
  });

  it("localizes the JSON and JSONL column name size limit with the size", () => {
    const error = {
      kind: "json-schema-limit",
      message: "engine text",
      fields: { size: "1100000", limit: "1048576" },
    };
    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind)).not.toBe(t("errorInternal"));
      expect(errorBody(t, error), code).toContain("1100000");
    }
  });

  it("localizes the JSON and JSONL record limit with the record number and size", () => {
    const error = {
      kind: "json-record-limit",
      message:
        "Record 3 encodes to 16777217 bytes as JSON, over the 16.0 MiB single-record limit Iqleb can read back, so it can't be written to JSON or JSONL. Convert to Parquet, Arrow or CSV instead.",
      fields: { row: "3", size: "16777217", limit: "16777216" },
    };
    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind)).not.toBe(t("errorInternal"));
      const body = errorBody(t, error);
      expect(body, code).toContain("16777217");
      expect(body, code).toContain("3");
    }
  });

  it("localizes the per-axis image refusal without the memory wording", () => {
    for (const [tag, side] of [
      ["image-too-wide", "wide"],
      ["image-too-tall", "tall"],
    ] as const) {
      const error = {
        kind: "needs-memory",
        message: "english fallback",
        fields: {
          path: "strip.png",
          detail: `40,000 px ${side}; Iqleb reads images at most 32,768 px wide and tall`,
          detailTag: tag,
          size: "40,000",
          sizeLimit: "32,768",
        },
      };
      const english = errorBody(makeTranslator("en"), error);
      expect(english).toBe(
        `'strip.png' is 40,000 px ${side}; Iqleb reads images at most 32,768 px wide and tall`,
      );
      for (const { code } of LANGS) {
        const body = errorBody(makeTranslator(code), error);
        expect(body, code).toContain("strip.png");
        expect(body, code).toContain("40,000");
        expect(body, code).toContain("32,768");
        expect(body, code).not.toContain("{");
        expect(body, code).not.toBe(error.message);
      }
    }
  });

  it("localizes the sheet extent refusal as a cell bound without the memory wording", () => {
    const error = {
      kind: "needs-memory",
      message: "english fallback",
      fields: {
        path: "far.xlsx",
        detail: "a sheet 'S' that spans 17,179,869,184 cells",
        detailTag: "excel-sheet-extent-too-big",
        sheet: "S",
        cells: "17,179,869,184",
        cellLimit: "1,073,741,824",
      },
    };
    expect(errorBody(makeTranslator("en"), error)).toBe(
      "'far.xlsx' has a sheet 'S' that spans 17,179,869,184 cells, above the limit of 1,073,741,824 cells. Most of the range is empty; export the populated range.",
    );
    for (const { code } of LANGS) {
      const body = errorBody(makeTranslator(code), error);
      expect(body, code).toContain("17,179,869,184");
      expect(body, code).toContain("1,073,741,824");
      expect(body, code).not.toContain("{");
      expect(body, code).not.toBe(error.message);
    }
  });

  it("localizes a repeated map-key refusal with its entry context", () => {
    const error = {
      kind: "map-key-collision",
      message:
        "Map entry 2 in column 'metadata.labels' renders the key 'a' more than once.",
      fields: {
        column: "metadata.labels",
        key: "a",
        entry: "2",
      },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind)).not.toBe(t("errorInternal"));
      const body = errorBody(t, error);
      expect(body, code).toContain("metadata.labels");
      expect(body, code).toContain("a");
      expect(body, code).toContain("2");
      expect(body, code).not.toBe(error.message);
    }
  });

  it("localizes a memory refusal's figures and advice without the stage or the environment variable", () => {
    const base = {
      path: "tiny.csv",
      detail: "conversion working set requires 256 MiB; limit is 255 MiB",
      detailTag: "memory-requirement",
      stage: "conversion working set",
      requiredMib: "256",
      limitMib: "255",
    };
    const plain = {
      kind: "needs-memory",
      message: "needs memory",
      fields: base,
    };
    const advised = {
      kind: "needs-memory",
      message: "needs memory",
      fields: { ...base, suggestMib: "256" },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      for (const error of [plain, advised]) {
        const body = errorBody(t, error);
        expect(body, code).toContain("tiny.csv");
        expect(body, code).toContain("256");
        expect(body, code).toContain("255");
        expect(body, code).not.toContain("IQLEB_");
        expect(body, code).not.toContain("conversion working set");
        expect(body, code).not.toContain("{");
        expect(body, code).not.toBe(error.message);
        expect(body, code).not.toBe(t("errorForeignQuote", { text: base.detail }));
      }
      expect(errorBody(t, advised), code).not.toBe(errorBody(t, plain));
    }
    expect(errorBody(makeTranslator("en"), advised)).toContain("Close other apps");
    expect(errorBody(makeTranslator("en"), plain)).not.toContain("Close other apps");
  });

  it("localizes a memory refusal whose size is unknown as more than the limit, without a figure", () => {
    const error = {
      kind: "needs-memory",
      message: "needs memory",
      fields: {
        path: "z.db",
        detail: "SQLite column 'b' of table 't' requires more than the 64 MiB limit",
        detailTag: "memory-requirement",
        stage: "SQLite column 'b' of table 't'",
        limitMib: "64",
      },
    };

    for (const { code } of LANGS) {
      const body = errorBody(makeTranslator(code), error);
      expect(body, code).toContain("64");
      expect(body, code).not.toContain("65");
      expect(body, code).not.toContain("{");
      expect(body, code).not.toContain("SQLite column");
    }
    expect(errorBody(makeTranslator("en"), error)).toContain("more than the 64 MiB");
  });

  it("localizes a Parquet metadata refusal with its chunk counts and only advises what can work", () => {
    const base = {
      path: "wide.csv",
      detail: "Parquet file metadata is too large",
      detailTag: "parquet-metadata-limit",
      columns: "1000",
      rowGroups: "83",
      chunks: "83000",
      limitChunks: "81723",
    };
    const plain = { kind: "needs-memory", message: "needs memory", fields: base };
    const advised = {
      kind: "needs-memory",
      message: "needs memory",
      fields: { ...base, suggestMib: "640", maxChunks: "160000" },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      for (const error of [plain, advised]) {
        const body = errorBody(t, error);
        expect(body, code).toContain("83000");
        expect(body, code).toContain("81723");
        expect(body, code).not.toContain("IQLEB_");
        expect(body, code).not.toContain("{");
        expect(body, code).not.toBe(error.message);
      }
      expect(errorBody(t, advised), code).toContain("160000");
      expect(errorBody(t, plain), code).not.toContain("160000");
    }
    expect(errorBody(makeTranslator("en"), advised)).toContain("Close other apps");
    expect(errorBody(makeTranslator("en"), plain)).not.toContain("Close other apps");
  });

  it("localizes an output reservation failure with its path and quoted OS detail", () => {
    const error = {
      kind: "output-reservation-failed",
      message:
        "Could not reserve an output beside 'D:\\rodata.parquet': Access is denied. (os error 5)",
      fields: {
        path: "D:\\rodata.parquet",
        detail: "Access is denied. (os error 5)",
        detailTag: "foreign",
      },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind), code).not.toBe(t("errorInternal"));
      const body = errorBody(t, error);
      expect(body, code).toContain("D:\\rodata.parquet");
      expect(body, code).toContain(t("errorForeignQuote", { text: error.fields.detail }));
      expect(body, code).not.toBe(error.message);
    }
  });

  it("localizes a missing output with its file and folder in every locale", () => {
    const error = {
      kind: "output-missing",
      message: "report.parquet is no longer in C:\\data. It may have been moved, renamed or deleted.",
      fields: { file: "report.parquet", folder: "C:\\data" },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind), code).not.toBe(t("errorInternal"));
      const body = errorBody(t, error);
      expect(body, code).toContain("report.parquet");
      expect(body, code).toContain("C:\\data");
      expect(body, code).not.toContain("{");
      if (code === "en") expect(body).toBe(error.message);
      else expect(body, code).not.toBe(error.message);
    }
  });

  it("localizes a missing original with its file and folder in every locale", () => {
    const error = {
      kind: "source-missing",
      message: "orders.csv is no longer in C:\data. It may have been moved, renamed or deleted.",
      fields: { file: "orders.csv", folder: "C:\data" },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind), code).toBe(t("errorSourceMissing"));
      expect(errorTitle(t, error.kind), code).not.toBe(t("errorOutputMissing"));
      const body = errorBody(t, error);
      expect(body, code).toContain("orders.csv");
      expect(body, code).toContain("C:\data");
      expect(body, code).not.toContain("{");
      if (code === "en") expect(body).toBe(error.message);
      else expect(body, code).not.toBe(error.message);
    }
  });

  it("localizes a missing file manager in every locale", () => {
    const error = {
      kind: "no-file-manager",
      message: "No file manager could be reached to show the folder.",
      fields: {},
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind), code).not.toBe(t("errorInternal"));
      const body = errorBody(t, error);
      expect(body, code).toBe(t("errorBodyNoFileManager"));
      expect(body, code).not.toBe(error.message);
      expect(body, code).not.toContain("{");
    }
  });

  it("localizes a missing application in every locale", () => {
    const error = {
      kind: "no-application",
      message: "No application is set to open this file.",
      fields: {},
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind), code).not.toBe(t("errorInternal"));
      const body = errorBody(t, error);
      expect(body, code).toBe(t("errorBodyNoApplication"));
      expect(body, code).not.toBe(error.message);
      expect(body, code).not.toContain("{");
    }
  });

  it("localizes output name exhaustion with its path and name limit", () => {
    const error = {
      kind: "output-name-exhausted",
      message:
        "No free output name remains for 'D:\\exports\\data.parquet' (tried the base name and suffixes 1 through 999).",
      fields: { path: "D:\\exports\\data.parquet", limit: "1000" },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind), code).not.toBe(t("errorInternal"));
      const body = errorBody(t, error);
      expect(body, code).toContain("D:\\exports\\data.parquet");
      expect(body, code).toContain("1000");
      expect(body, code).not.toBe(error.message);
    }
  });

  it("localizes a non-Unicode name refusal with its path", () => {
    const error = {
      kind: "non-unicode-name",
      message:
        "'D:\\dropped\\caf\uFFFD.csv' has a name that isn't valid Unicode, so its output couldn't be opened or revealed from the app. Rename the file, then convert it again.",
      fields: { path: "D:\\dropped\\caf\uFFFD.csv" },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind), code).not.toBe(t("errorInternal"));
      const body = errorBody(t, error);
      expect(body, code).toContain("D:\\dropped\\caf\uFFFD.csv");
      expect(body, code).not.toBe(error.message);
    }
  });

  it("localizes a folder refusal with its path in every language", () => {
    const error = {
      kind: "input-is-folder",
      message: "'D:\\data\\sales.parquet' is a folder, not a file.",
      fields: { path: "D:\\data\\sales.parquet" },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind), code).not.toBe(t("errorInternal"));
      const body = errorBody(t, error);
      expect(body, code).toContain("D:\\data\\sales.parquet");
      expect(body, code).not.toBe(error.message);
    }
  });

  it("translates a document refusal's reason and quotes the engine's detail", () => {
    const detail =
      "multi-column or overlapping reading order is not unambiguous in PDF-1";
    const error = {
      kind: "document-refused",
      message: `'C:\\Users\\me\\report.pdf' was refused during document processing (unsupported-feature at pdf-parser): ${detail}`,
      fields: {
        path: "C:\\Users\\me\\report.pdf",
        code: "unsupported-feature",
        stage: "pdf-parser",
        detail,
        detailTag: "document-refused",
      },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, error.kind), code).not.toBe(t("errorInternal"));
      const body = errorBody(t, error);
      expect(body, code).not.toBe(error.message);
      expect(body, code).toContain(error.fields.path);
      const quoted = t("errorForeignQuote", { text: detail });
      expect(body, code).toContain(quoted);
      const sentence = body.replace(quoted, "");
      expect(sentence, code).not.toContain(error.fields.code);
      expect(sentence, code).not.toContain(error.fields.stage);

      const unexplained = {
        ...error,
        fields: { ...error.fields, code: "validation", stage: "reopen" },
      };
      expect(errorBody(t, unexplained), code).toContain(quoted);
    }
  });

  it("explains an encrypted Parquet refusal as encryption with a next step in every language", () => {
    const path = "C:\\Users\\me\\enc_footer.parquet";
    const error = {
      kind: "document-refused",
      message: `'${path}' was refused during document processing (encrypted at parquet-footer): the Parquet file is encrypted`,
      fields: {
        path,
        code: "encrypted",
        stage: "parquet-footer",
        detail: "the Parquet file is encrypted",
        detailTag: "document-encrypted",
      },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const body = errorBody(t, error);
      expect(body, code).toBe(t("errorBodyDocumentRefusedEncrypted", { path }));
      expect(body, code).not.toBe(error.message);
      expect(body, code).not.toContain("parquet-footer");
    }
  });

  it("explains an HTML page in an unreadable encoding as unsupported with its detail in every language", () => {
    const path = "C:\\Users\\me\\page.html";
    const detail =
      "HTML input declares the shift_jis encoding, which Iqleb does not read; re-save the page as UTF-8";
    const error = {
      kind: "document-refused",
      message: `'${path}' was refused during document processing (unsupported-encoding at html-read): ${detail}`,
      fields: { path, code: "unsupported-encoding", stage: "html-read", detail, detailTag: "document-refused" },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const body = errorBody(t, error);
      expect(body, code).toContain(t("errorForeignQuote", { text: detail }));
      expect(body, code).not.toContain("html-read");
      expect(body, code).not.toContain("unsupported-encoding");
      expect(body, code).not.toBe(t("errorBodyDocumentRefused", { path, code: "x", stage: "y", detail }));
    }
  });

  it("tells a same-family pair with no converter apart from a file already in that format", () => {
    const error = {
      kind: "unsupported-conversion",
      message:
        "Converting PDF document to MARKDOWN isn't supported — Iqleb has no converter between these two formats. Pick a different target.",
      fields: {
        from: "PDF document",
        to: "MARKDOWN",
        reason: "unsupported-pair",
        fromFamily: "document",
        toFamily: "document",
      },
    };
    const twin = { ...error, fields: { ...error.fields, reason: "same-family" } };
    const cross = {
      ...error,
      fields: { ...error.fields, reason: "cross-family", toFamily: "tabular" },
    };
    const unknown = { ...error, fields: { ...error.fields, reason: "future-reason" } };

    expect(errorBody(makeTranslator("en"), error)).toBe(error.message.replace("isn't", "isn’t"));
    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      const body = errorBody(t, error);
      expect(body, code).toContain("PDF document");
      expect(body, code).toContain("MARKDOWN");
      expect(body, code).not.toBe(errorBody(t, twin));
      expect(errorBody(t, cross), code).toContain(t("familyTabular"));
      expect(errorBody(t, unknown), code).toBe(error.message);
    }
  });

  it("names each Text options marker by its field label in every locale", () => {
    for (const option of ["quote", "escape", "comment"] as const) {
      const error = {
        kind: "invalid-dialect-marker",
        message: `The ${option} must be a single ASCII character (or '\\t' for tab), got 'ab'.`,
        fields: { option, given: "ab" },
      };

      for (const { code } of LANGS) {
        const t = makeTranslator(code);
        expect(errorTitle(t, error.kind), code).not.toBe(t("errorInternal"));
        const body = errorBody(t, error);
        expect(body, `${code}: ${option}`).toContain(t(option));
        expect(body, `${code}: ${option}`).toContain(code === "ar" ? "'\u2068ab\u2069'" : "'ab'");
        expect(body, `${code}: ${option}`).toContain("ASCII");
        expect(body.replace(t(option), ""), `${code}: ${option}`).not.toMatch(
          /\b(delimiter|quote|escape|comment)\b/,
        );
      }
    }
  });

  it("states the ASCII limit of a rejected delimiter in every locale", () => {
    const error = {
      kind: "invalid-delimiter",
      message: "The delimiter must be a single ASCII character (or '\t' for tab), got '¬'.",
      fields: { option: "delimiter", given: "¬" },
    };

    for (const { code } of LANGS) {
      const body = errorBody(makeTranslator(code), error);
      expect(body, code).toContain("ASCII");
      expect(body, code).toContain(code === "ar" ? "'\u2068¬\u2069'" : "'¬'");
    }
  });

  it("explains both Text options marker conflicts in every locale", () => {
    const sameMarker = {
      kind: "invalid-csv-dialect",
      message: "Invalid delimited-text dialect: delimiter and quote must differ.",
      fields: { reason: "same-marker", marker: "delimiter", otherMarker: "quote" },
    };
    const controlCharacter = {
      kind: "invalid-csv-dialect",
      message:
        "Invalid delimited-text dialect: comment cannot be a newline, carriage return, or control character.",
      fields: { reason: "control-character", marker: "comment" },
    };

    for (const { code } of LANGS) {
      const t = makeTranslator(code);
      expect(errorTitle(t, sameMarker.kind), code).not.toBe(t("errorInternal"));
      const same = errorBody(t, sameMarker);
      const control = errorBody(t, controlCharacter);
      expect(same, code).toContain(t("delimiter"));
      expect(same, code).toContain(t("quote"));
      expect(control, code).toContain(t("comment"));
      for (const sentence of [
        same.replace(t("delimiter"), "").replace(t("quote"), ""),
        control.replace(t("comment"), ""),
      ]) {
        expect(sentence, code).not.toMatch(
          /\b(delimiter|quote|escape|comment)\b|same-marker|control-character/,
        );
      }

      for (const fields of [
        { ...sameMarker.fields, reason: "future-problem" },
        { ...sameMarker.fields, otherMarker: "separator" },
      ]) {
        expect(errorBody(t, { ...sameMarker, fields }), code).toBe(sameMarker.message);
      }
    }
  });

  it("renders Iqleb-authored nested detail and value tags in Arabic", () => {
    const error = {
      kind: "invalid-data",
      message:
        "'input.json' isn't valid — expected an object or an array of objects: expected integer but found '9e99' at record 3",
      fields: {
        path: "input.json",
        expected: "an object or an array of objects",
        expectedTag: "object-or-array-of-objects",
        detail: "expected integer but found '9e99' at record 3",
        detailTag: "json-value-wrong-type",
        wanted: "integer",
        found: "9e99",
        atKind: "record",
        atNumber: "3",
      },
    };

    const arabic = errorBody(makeTranslator("ar"), error);
    expect(arabic).toContain("عدد صحيح");
    expect(arabic).toContain("السجل 3");
    expect(arabic).not.toContain("expected integer");
    expect(errorBody(makeTranslator("en"), error)).toBe(error.message.replace("isn't", "isn’t"));
  });

  it("renders Iqleb-authored nested detail and value tags in Spanish", () => {
    const error = {
      kind: "invalid-data",
      message:
        "'input.json' isn't valid — expected an object or an array of objects: expected integer but found '9e99' at record 3",
      fields: {
        path: "input.json",
        expected: "an object or an array of objects",
        expectedTag: "object-or-array-of-objects",
        detail: "expected integer but found '9e99' at record 3",
        detailTag: "json-value-wrong-type",
        wanted: "integer",
        found: "9e99",
        atKind: "record",
        atNumber: "3",
      },
    };

    const spanish = errorBody(makeTranslator("es"), error);
    expect(spanish).toContain("un entero");
    expect(spanish).toContain("registro 3");
    expect(spanish).not.toContain("expected integer");
    expect(spanish).not.toBe(error.message);
  });

  it("quotes dependency and OS text instead of attempting to translate it", () => {
    const error = {
      kind: "read-failed",
      message: "Failed while reading 'input.arrow': Unexpected EOF",
      fields: {
        path: "input.arrow",
        detail: "Unexpected EOF",
        detailTag: "foreign",
      },
    };

    const arabic = errorBody(makeTranslator("ar"), error);
    expect(arabic).toContain("«Unexpected EOF»");
    expect(arabic).not.toBe(error.message);
  });

  it("keeps a nested parser message as a quoted foreign value", () => {
    const error = {
      kind: "invalid-data",
      message:
        "'input.jsonl' isn't valid — expected JSONL: expected value at line 7, col 1",
      fields: {
        path: "input.jsonl",
        expected: "JSONL",
        expectedTag: "name",
        detail: "expected value at line 7, col 1",
        detailTag: "jsonl-line-not-json",
        line: "7",
        col: "1",
        innerMessage: "expected value",
      },
    };

    const arabic = errorBody(makeTranslator("ar"), error);
    expect(arabic).toContain("السطر 7");
    expect(arabic).toContain("«expected value»");
    const english = errorBody(makeTranslator("en"), error);
    expect(english).toContain("“expected value”");
    expect(english).toContain("at line 7, col 1");
  });

  it("translates owned write recovery advice while quoting its foreign cause", () => {
    const error = {
      kind: "write-failed",
      message:
        "Failed while writing 'C:\\locked': permission denied. Choose another output directory, create it, or make it writable, then try again.",
      fields: {
        path: "C:\\locked",
        detail:
          "permission denied. Choose another output directory, create it, or make it writable, then try again.",
        detailTag: "output-directory-reservation-failed",
        innerMessage: "permission denied",
      },
    };

    const arabic = errorBody(makeTranslator("ar"), error);
    expect(arabic).toContain("اختر دليل إخراج آخر");
    expect(arabic).toContain("«permission denied»");
    expect(arabic).not.toContain("Choose another output directory");
    const english = errorBody(makeTranslator("en"), error);
    expect(english).toContain("“permission denied”");
    expect(english).toContain("Choose another output directory");
  });

  it("gives open-file limit advice that the app can follow in every language", () => {
    const inner = "Too many open files (os error 24)";
    const advice =
      "The open-file limit is too low: raise it with `ulimit -n` or run fewer conversions at once (--jobs on the command line), then try again.";
    const errors = [
      {
        kind: "write-failed",
        message: `Failed while writing '.': ${inner}. ${advice}`,
        fields: {
          path: ".",
          detail: inner,
          detailTag: "output-open-file-limit",
          innerMessage: inner,
        },
      },
      {
        kind: "io",
        message: `Could not read 'a.xlsx': ${inner}. ${advice}`,
        fields: {
          path: "a.xlsx",
          detail: inner,
          detailTag: "input-open-file-limit",
          innerMessage: inner,
        },
      },
    ];

    for (const error of errors) {
      for (const language of CODES) {
        const body = errorBody(makeTranslator(language), error);
        expect(body).toContain(inner);
        expect(body).not.toContain("ulimit");
        expect(body).not.toContain("--jobs");
      }
      const arabic = errorBody(makeTranslator("ar"), error);
      expect(arabic).toContain(`«${inner}»`);
      expect(arabic).not.toContain("Close other apps");
      const english = errorBody(makeTranslator("en"), error);
      expect(english).toContain(`“${inner}”`);
      expect(english).toContain("Close other apps or convert fewer files at a time");
      expect(english).not.toContain("Choose another output directory");
    }
  });

  it("translates the owned Parquet worker failure", () => {
    const error = {
      kind: "write-failed",
      message: "Failed while writing 'output.parquet': encode workers terminated unexpectedly",
      fields: {
        path: "output.parquet",
        detail: "encode workers terminated unexpectedly",
        detailTag: "parquet-encode-workers-terminated",
      },
    };

    const arabic = errorBody(makeTranslator("ar"), error);
    expect(arabic).toContain("توقّف عمّال ترميز Parquet على نحو غير متوقّع");
    expect(arabic).not.toContain("encode workers terminated unexpectedly");
    expect(errorBody(makeTranslator("en"), error)).toBe(error.message);
  });

  it("translates the refusal to replace an output that isn't a regular file", () => {
    const error = {
      kind: "write-failed",
      message:
        "Failed while writing '/dev/null': Iqleb replaces only regular files, not symbolic links, devices, pipes or directories.",
      fields: {
        path: "/dev/null",
        detail:
          "Iqleb replaces only regular files, not symbolic links, devices, pipes or directories.",
        detailTag: "output-not-regular-file",
      },
    };

    const arabic = errorBody(makeTranslator("ar"), error);
    expect(arabic).toContain("الملفات العادية فقط");
    expect(arabic).not.toContain("regular files");
    expect(errorBody(makeTranslator("en"), error)).toBe(error.message);
  });

  it("translates the advice for an output name the file system refuses", () => {
    const inner =
      "The filename, directory name, or volume label syntax is incorrect. (os error 123)";
    const advice =
      "The file name is too long or contains a character the file system doesn’t allow. Shorten the name or remove that character, then try again.";
    const error = {
      kind: "write-failed",
      message: `Failed while writing 'C:\\out\\a?b.jsonl': ${inner}. ${advice}`,
      fields: {
        path: "C:\\out\\a?b.jsonl",
        detail: `${inner}. ${advice}`,
        detailTag: "output-name-rejected",
        innerMessage: inner,
      },
    };

    const arabic = errorBody(makeTranslator("ar"), error);
    expect(arabic).toContain("اسم الملف طويل جدًا");
    expect(arabic).toContain(`«${inner}»`);
    expect(arabic).not.toContain("The file name is too long");
    const english = errorBody(makeTranslator("en"), error);
    expect(english).toContain(`“${inner}”`);
    expect(english).toContain(advice);
    expect(english).not.toContain("Choose another output directory");
  });

  it("translates lossless sample refusals with the original color layout", () => {
    const error = {
      kind: "no-lossless-mode",
      message:
        "Lossless output (--lossless on the command line) isn't available for BMP: its encoder cannot preserve L16 sample depth and channels.",
      fields: {
        format: "BMP",
        detail: "its encoder cannot preserve L16 sample depth and channels.",
        detailTag: "lossless-image-color-unsupported",
        color: "L16",
      },
    };

    expect(errorBody(makeTranslator("en"), error)).toBe(
      `Keeping every pixel exactly isn’t available for BMP: ${error.fields.detail}`,
    );
    for (const locale of TRANSLATED) {
      const body = errorBody(makeTranslator(locale), error);
      expect(body).toContain("BMP");
      expect(body).toContain("L16");
      expect(body).not.toContain("{color}");
      expect(body).not.toContain("its encoder cannot preserve");
    }
  });

  it("translates the lossless refusal of a 16-bit animated PNG", () => {
    const error = {
      kind: "no-lossless-mode",
      message:
        "Lossless output (--lossless on the command line) isn't available for PNG: Iqleb reads a 16-bit animated PNG (Rgba16) at 8 bits, so exact sample preservation can't be kept for any target.",
      fields: {
        format: "PNG",
        detail:
          "Iqleb reads a 16-bit animated PNG (Rgba16) at 8 bits, so exact sample preservation can't be kept for any target.",
        detailTag: "lossless-apng-read-at-8-bit",
        color: "Rgba16",
      },
    };

    expect(errorBody(makeTranslator("en"), error)).toBe(
      `Keeping every pixel exactly isn’t available for PNG: ${error.fields.detail.replace("'", "’")}`,
    );
    for (const locale of TRANSLATED) {
      const body = errorBody(makeTranslator(locale), error);
      expect(body).toContain("PNG");
      expect(body).toContain("Rgba16");
      expect(body).not.toContain("{color}");
      expect(body).not.toContain("Iqleb reads a 16-bit");
    }
  });

  it("translates a chart sheet refused as holding no cells", () => {
    const error = {
      kind: "empty-input",
      message:
        "'charted.xlsx' contains no data to convert — sheet 'Chart1' is a chart sheet, which holds no cells.",
      fields: {
        path: "charted.xlsx",
        detail: " — sheet 'Chart1' is a chart sheet, which holds no cells",
        detailTag: "sheet-is-chart",
        sheet: "Chart1",
      },
    };

    expect(errorBody(makeTranslator("en"), error)).toBe(error.message);
    for (const locale of TRANSLATED) {
      const body = errorBody(makeTranslator(locale), error);
      expect(body).toContain("charted.xlsx");
      expect(body).toContain("Chart1");
      expect(body).not.toContain("{sheet}");
      expect(body).not.toContain("chart sheet");
    }
  });

  it("tells an error-only sheet from a blank one", () => {
    const blank = {
      kind: "empty-input",
      message: "'book.xlsx' contains no data to convert — sheet 'Data' is empty.",
      fields: {
        path: "book.xlsx",
        detail: " — sheet 'Data' is empty",
        detailTag: "sheet-is-empty",
        sheet: "Data",
      },
    };
    const errorsOnly = {
      kind: "empty-input",
      message: "'book.xlsx' contains no data to convert — sheet 'Data' holds only error values.",
      fields: {
        path: "book.xlsx",
        detail: " — sheet 'Data' holds only error values",
        detailTag: "sheet-is-empty",
        sheet: "Data",
        errorsOnly: "true",
      },
    };

    expect(errorBody(makeTranslator("en"), blank)).toBe(blank.message);
    expect(errorBody(makeTranslator("en"), errorsOnly)).toBe(errorsOnly.message);
    for (const locale of TRANSLATED) {
      const t = makeTranslator(locale);
      const emptyBody = errorBody(t, blank);
      const errorsBody = errorBody(t, errorsOnly);
      expect(errorsBody).not.toBe(emptyBody);
      expect(errorsBody).toContain("Data");
      expect(errorsBody).not.toContain("{sheet}");
      expect(errorsBody).not.toContain("holds only error values");
    }
  });

  it("localizes the SQLite unfinished-journal refusal", () => {
    const detail =
      "a crashed writer left an unfinished transaction journal beside this database, and SQLite can't roll it back while Iqleb reads read-only. Open the database once in SQLite to recover it, or copy the database file without its -journal file.";
    const error = {
      kind: "read-failed",
      message: `Failed while reading 'hot.db': ${detail}`,
      fields: { path: "hot.db", detail, detailTag: "sqlite-hot-journal" },
    };

    expect(errorBody(makeTranslator("en"), error)).toContain("-journal");
    for (const locale of TRANSLATED) {
      const body = errorBody(makeTranslator(locale), error);
      expect(body).toContain("hot.db");
      expect(body).not.toContain("a crashed writer");
    }
  });

  it("localizes the SQLite WAL database that needs a writable folder", () => {
    const detail =
      "this database is in SQLite's WAL mode, so SQLite must create a <name>-shm file beside it to read it, and it can't in this folder. Copy the database file to a folder you can write to, then try again.";
    const error = {
      kind: "read-failed",
      message: `Failed while reading 'wal.db': ${detail}`,
      fields: {
        path: "wal.db",
        detail,
        detailTag: "sqlite-wal-needs-writable-folder",
      },
    };

    expect(errorBody(makeTranslator("en"), error)).toContain("-shm");
    for (const locale of TRANSLATED) {
      const body = errorBody(makeTranslator(locale), error);
      expect(body).toContain("wal.db");
      expect(body).not.toContain("WAL mode");
    }
  });

  it("localizes a Windows SQLite path that contains invalid Unicode", () => {
    const error = {
      kind: "read-failed",
      message:
        "Failed while reading 'data-�.sqlite': SQLite on Windows needs a path that contains only valid Unicode characters. Rename the database file or its parent folders, then try again.",
      fields: {
        path: "data-�.sqlite",
        detail:
          "SQLite on Windows needs a path that contains only valid Unicode characters. Rename the database file or its parent folders, then try again.",
        detailTag: "sqlite-path-not-unicode",
      },
    };

    const english = errorBody(makeTranslator("en"), error);
    expect(english).toContain("data-�.sqlite");
    expect(english).toContain("valid Unicode");
    expect(english.toLowerCase()).toContain("rename");
    for (const locale of TRANSLATED) {
      const body = errorBody(makeTranslator(locale), error);
      expect(body).toContain("data-�.sqlite");
      expect(body).not.toContain("SQLite on Windows needs");
    }
  });

  it("falls back to the engine message for an unknown detail tag", () => {
    const error = {
      kind: "read-failed",
      message: "Failed while reading 'input.arrow': future parser detail",
      fields: {
        path: "input.arrow",
        detail: "future parser detail",
        detailTag: "future-parser-detail",
      },
    };

    expect(errorBody(makeTranslator("ar"), error)).toBe(error.message);
  });
});

describe("localized error details for newer engine tags", () => {
  const CASES: { tag: string; fields: Record<string, string> }[] = [
    { tag: "jpeg-variant-unsupported", fields: { variant: "arithmetic-coded (SOF9)" } },
    { tag: "bmp-variant-unsupported", fields: { variant: "OS/2 v2 header" } },
    { tag: "tiff-page-unsupported", fields: { page: "2", innerMessage: "JPEG-in-TIFF strips" } },
    { tag: "image-holds-other-format", fields: { actual: "WebP", extension: "webp" } },
    { tag: "comic-page-holds-other-format", fields: { entry: "2.jpg", actual: "PNG", extension: "png" } },
    { tag: "input-variant-unsupported", fields: { innerMessage: "the Avro codec 'xz' isn't supported" } },
    { tag: "ods-output-too-large", fields: { innerMessage: "the table's content.xml would be larger than the limit" } },
    { tag: "split-too-many-sheets", fields: { limit: "200" } },
    { tag: "split-column-not-found", fields: { column: "branch", available: "'id', 'City'" } },
    { tag: "split-column-not-found", fields: { column: "Citty", available: "'id', 'City', 'amount', …", closest: "City" } },
    { tag: "split-pending-rows", fields: { limit: "256.0 MiB" } },
    { tag: "sqlite-schema-too-large", fields: { innerMessage: "its schema counts as 60,001 schema objects, and Iqleb reads at most 60,000" } },
    { tag: "workbook-damaged", fields: { innerMessage: "its FAT sectors cannot be read" } },
    { tag: "image-damaged", fields: { innerMessage: "the PNG data is damaged" } },
    { tag: "image-refused", fields: { innerMessage: "no images to put in the icon" } },
    { tag: "not-read-as-table", fields: { innerMessage: "audio files convert through the audio path, not as tables" } },
    { tag: "csv-option-refused", fields: { innerMessage: "column 'a' is given a declared type more than once" } },
    { tag: "people-refused", fields: { innerMessage: "a contact file has no BEGIN:VCARD line" } },
    { tag: "read-interrupted", fields: { innerMessage: "the file changed while it was being read" } },
    { tag: "sqlite-refused", fields: { innerMessage: "table 'a' needs the SQLite module 'm', which this build of Iqleb doesn't include" } },
    { tag: "resources-held", fields: { innerMessage: "process conversion resources are held by an active progress callback; retry this file after the callback returns" } },
    { tag: "media-refused", fields: { innerMessage: "a comic archive puts every page image in the PDF, so no page can be chosen (--page on the command line)" } },
    { tag: "batch-over-budget", fields: { innerMessage: "a record batch decompresses to 64 MiB, above the 32 MiB that can be decoded at once" } },
    { tag: "csv-parse-refused", fields: { innerMessage: "Cannot parse 'x' as a number at line 10022" } },
    { tag: "avro-refused", fields: { innerMessage: "one Avro record expands past the 67108864-byte batch safety limit" } },
    { tag: "read-refused", fields: { innerMessage: "the file has extra bytes after the end of the compressed data, starting at byte 41" } },
    { tag: "json-refused", fields: { innerMessage: "the array under key 'results' holds a number at record 2 rather than an object" } },
    { tag: "memory-limit-refused", fields: { innerMessage: "pipeline batch requires 300 MiB; the address-space limit (ulimit -v) binds and leaves 100 MiB after 64 MiB of overhead; raising it to 307200 KiB or more would allow it" } },
    { tag: "output-refused", fields: { innerMessage: "verification is not available for PDF output" } },
    { tag: "xml-records-refused", fields: { innerMessage: "it has no element below the root to read as a record" } },
    { tag: "html-tables-refused", fields: { innerMessage: "it has no <table> element to read" } },
    { tag: "ods-refused", fields: { innerMessage: "column 'a' contains U+000B, a character an XML document such as ODS content can't hold" } },
    { tag: "workbook-over-limit", fields: { innerMessage: "one sheet cell exceeds the limit of 100 bytes of XML" } },
    { tag: "orc-top-level-not-struct", fields: { root: "bigint" } },
    { tag: "orc-codec-unsupported", fields: { codec: "LZO" } },
    { tag: "image-chunk-checksum", fields: { chunk: "IDAT" } },
    { tag: "file-ends-early", fields: {} },
    { tag: "json-too-many-fields", fields: { limit: "10000", atKind: "record", atNumber: "7" } },
    { tag: "json-schema-too-large", fields: { limit: "1 MiB", atKind: "line", atNumber: "3" } },
    { tag: "json-record-too-large", fields: { limit: "64 MiB", atKind: "record", atNumber: "12" } },
    { tag: "json-member-too-large", fields: { key: "payload", limit: "64 MiB" } },
    { tag: "json-key-too-large", fields: { limit: "64 MiB" } },
    { tag: "json-nested-too-deep", fields: {} },
    { tag: "nested-cell-too-large", fields: { column: "payload.items", limit: "1 MiB" } },
    { tag: "table-pdf-text-limit", fields: { limit: "16.0 MiB" } },
    { tag: "table-pdf-cell-limit", fields: { limit: "1,000,000", row: "3", column: "2" } },
    { tag: "table-pdf-glyph-limit", fields: { limit: "8,000,000" } },
    { tag: "table-pdf-row-too-tall", fields: { row: "4" } },
    { tag: "excel-date-time-unparseable", fields: { value: "2024-13-45" } },
    { tag: "quoted-field-not-closed", fields: { line: "5" } },
    { tag: "text-after-closing-quote", fields: { line: "5", closingLine: "7" } },
  ];

  it.each(CASES)("localizes $tag in every language", ({ tag, fields }) => {
    const detail = `engine English for ${tag}`;
    const error = {
      kind: "invalid-data",
      message: `'in.csv' isn't valid — expected CSV: ${detail}`,
      fields: {
        path: "in.csv",
        expected: "CSV",
        expectedTag: "name",
        detail,
        detailTag: tag,
        ...fields,
      },
    };

    for (const { code } of LANGS) {
      const body = errorBody(makeTranslator(code), error);
      expect(body, code).toContain("in.csv");
      for (const value of Object.entries(fields)
        .filter(([name]) => name !== "atKind")
        .map(([, text]) => text)) {
        expect(body, `${code}: ${value}`).toContain(value);
      }
      expect(body, code).not.toContain("{");
      expect(body, code).not.toContain(detail);
      if (fields.atKind !== undefined && code !== "en") {
        expect(body, code).not.toContain(fields.atKind);
      }
    }
  });
});

describe("localized Parquet refusals", () => {
  const CASES: { tag: string; fields: Record<string, string>; shown: string[] }[] = [
    { tag: "parquet-codec-unsupported", fields: { codec: "LZO" }, shown: ["LZO", "zstd"] },
    { tag: "parquet-wide-integer", fields: { column: "a", bits: "128" }, shown: ["a", "128", "Int64"] },
    { tag: "parquet-encoding-unsupported", fields: { encoding: "ALP" }, shown: ["ALP"] },
    { tag: "parquet-flba-timestamp", fields: { column: "stamp" }, shown: ["stamp", "FIXED_LEN_BYTE_ARRAY"] },
    {
      tag: "parquet-page-checksum-mismatch",
      fields: { column: "price", rowGroup: "3" },
      shown: ["price", "3"],
    },
    {
      tag: "parquet-delta-lengths-invalid",
      fields: { column: "price", rowGroup: "3" },
      shown: ["price", "3"],
    },
  ];

  it.each(CASES)("localizes $tag in every language", ({ tag, fields, shown }) => {
    const detail = `engine English for ${tag}`;
    const error = {
      kind: "read-failed",
      message: `Failed while reading 'x.parquet': ${detail}`,
      fields: { path: "x.parquet", detail, detailTag: tag, ...fields },
    };

    for (const { code } of LANGS) {
      const body = errorBody(makeTranslator(code), error);
      expect(body, code).toContain("x.parquet");
      for (const value of shown) {
        expect(body, `${code}: ${value}`).toContain(value);
      }
      expect(body, code).not.toContain("{");
      expect(body, code).not.toContain(detail);
    }
  });

  it.each([
    [
      "parquet-page-checksum-mismatch",
      "a data page is damaged: column 'price' (row group 3) holds a page whose bytes do not match its stored checksum",
    ],
    [
      "parquet-delta-lengths-invalid",
      "a data page is damaged: column 'price' (row group 3) holds a delta-encoded page whose lengths contradict one another",
    ],
  ])("shows the English sentence for %s", (tag, sentence) => {
    const error = {
      kind: "read-failed",
      message: "Failed while reading 'x.parquet': engine text",
      fields: { path: "x.parquet", detail: "engine text", detailTag: tag, column: "price", rowGroup: "3" },
    };
    const body = errorBody(makeTranslator("en"), error);
    expect(body).toContain(sentence);
    expect(body).not.toContain("{");
  });
});

describe("isCancellation", () => {
  it("accepts the cancelled kind and a document refusal coded cancelled only", () => {
    expect(isCancellation({ kind: "cancelled" })).toBe(true);
    expect(isCancellation({ kind: "document-refused", fields: { code: "cancelled" } })).toBe(true);
    expect(isCancellation({ kind: "document-refused", fields: { code: "encrypted" } })).toBe(false);
    expect(isCancellation({ kind: "document-refused" })).toBe(false);
    expect(isCancellation({ kind: "write-failed", fields: { code: "cancelled" } })).toBe(false);
  });
});

describe("toAppError", () => {
  it.each([
    ["a string", "invalid args `dialect`", "invalid args `dialect`"],
    ["an Error", new Error("plugin exploded"), "plugin exploded"],
    ["an object with a message", { message: "no kind here" }, "no kind here"],
  ])("turns %s into an internal error carrying its text", (_, value, message) => {
    expect(toAppError(value)).toEqual({ kind: "internal", message, fields: {} });
  });

  it.each([null, undefined, {}, 42, ""])("gives %j an empty message", (value) => {
    expect(toAppError(value)).toEqual({ kind: "internal", message: "", fields: {} });
  });

  it("keeps an AppError as it is", () => {
    const error = { kind: "cancelled", message: "stopped", fields: { stage: "commit" } };
    expect(toAppError(error)).toEqual(error);
  });

  it("fills in missing fields of an object that has a kind", () => {
    expect(toAppError({ kind: "io", message: "boom" })).toEqual({ kind: "io", message: "boom", fields: {} });
  });

  it.each(LANGS.map((entry) => entry.code))("shows a non-empty localized body in %s for an empty message", (lang) => {
    const t = makeTranslator(lang);
    const body = errorBody(t, toAppError(null));
    expect(body).not.toBe("");
    expect(body).toBe(t("errorBodyUnknown"));
    expect(errorTitle(t, toAppError(null).kind)).toBe(t("errorInternal"));
  });

  it("keeps the real text as the body when there is one", () => {
    expect(errorBody(makeTranslator("fr"), toAppError("dialog plugin failed"))).toBe("dialog plugin failed");
  });

  it("still recognises cancellation", () => {
    expect(isCancellation(toAppError({ kind: "cancelled", message: "", fields: {} }))).toBe(true);
    expect(isCancellation(toAppError("cancelled"))).toBe(false);
  });
});
