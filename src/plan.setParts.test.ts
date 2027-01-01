import { describe, expect, it } from "vitest";
import { makeTranslator, type Lang } from "./i18n";
import { setParts } from "./plan";
import { SETTINGS, type SettingId, type SettingValues } from "./settingsRegistry";
import { defaults } from "./testing/inspection";

const { image, pdf, audio, dialect } = defaults();
const every = SETTINGS.map(({ id }) => id);

const WORDS: [SettingId, Partial<SettingValues>, Record<Lang, string>][] = [
  [
    "separator",
    { dialect: { ...dialect, delimiter: ";" } },
    { en: "Split on semicolons", ar: "يُفصل باستخدام \u2068الفاصلة المنقوطة\u2069", es: "Separado por el punto y coma", fr: "Séparé par le point-virgule" },
  ],
  [
    "separator",
    { dialect: { ...dialect, delimiter: "^" } },
    { en: "Split on “^”", ar: "يُفصل باستخدام \u2068“^”\u2069", es: "Separado por “^”", fr: "Séparé par “^”" },
  ],
  [
    "encoding",
    { dialect: { ...dialect, encoding: "windows-1256" } },
    { en: "Read as Windows-1256", ar: "يُقرأ بترميز Windows-1256", es: "Leído como Windows-1256", fr: "Lu en Windows-1256" },
  ],
  [
    "firstLine",
    { dialect: { ...dialect, noHeader: true } },
    { en: "First row is data", ar: "الصف الأول بيانات", es: "La primera fila contiene datos", fr: "La première ligne contient des données" },
  ],
  [
    "columnTypes",
    { dialect: { ...dialect, allStrings: true } },
    { en: "Every column as text", ar: "كل الأعمدة كنص", es: "Todas las columnas como texto", fr: "Toutes les colonnes comme du texte" },
  ],
  [
    "columnTypes",
    { textByDefault: true },
    { en: "Column types detected", ar: "اكتُشفت أنواع الأعمدة", es: "Tipos de columna detectados", fr: "Types de colonne détectés" },
  ],
  ["pageSize", { pdf: { ...pdf, pageSize: "a4" } }, { en: "A4", ar: "A4", es: "A4", fr: "A4" }],
  ["pageSize", { pdf: { ...pdf, pageSize: "letter" } }, { en: "US Letter", ar: "Letter الأمريكي", es: "Carta (EE. UU.)", fr: "Lettre US" }],
  ["margin", { pdf: { ...pdf, marginMm: 12 } }, { en: "12 mm margin", ar: "هامش \u206812\u2069 مم", es: "margen de 12 mm", fr: "marge de 12 mm" }],
  ["orientation", { pdf: { ...pdf, orientation: "landscape" } }, { en: "Landscape", ar: "أفقي", es: "Horizontal", fr: "Paysage" }],
  ["orientation", { pdf: { ...pdf, orientation: "portrait" } }, { en: "Portrait", ar: "عمودي", es: "Vertical", fr: "Portrait" }],
  [
    "repeatHeader",
    { pdf: { ...pdf, repeatHeader: false } },
    {
      en: "Header on the first page only",
      ar: "صف العناوين في الصفحة الأولى فقط",
      es: "Encabezado solo en la primera página",
      fr: "En-tête sur la première page seulement",
    },
  ],
  ["codec", { codec: "zstd" }, { en: "zstd compression", ar: "ضغط zstd", es: "compresión zstd", fr: "compression zstd" }],
  ["codec", { codec: "none" }, { en: "No compression", ar: "بلا ضغط", es: "Sin compresión", fr: "Sans compression" }],
  ["zstdLevel", { zstdLevel: "9" }, { en: "zstd level 9", ar: "مستوى zstd \u20689\u2069", es: "Nivel de zstd 9", fr: "Niveau zstd 9" }],
  [
    "rowGroupSize",
    { rowGroupSize: "50000" },
    {
      en: "Row group size 50,000",
      ar: "حجم مجموعة الصفوف \u206850,000\u2069",
      es: "Tamaño del grupo de filas 50.000",
      fr: "Taille du groupe de lignes 50\u202f000",
    },
  ],
  ["quality", { image: { ...image, quality: 60 } }, { en: "Quality 60", ar: "الجودة \u206860\u2069", es: "Calidad 60", fr: "Qualité 60" }],
  [
    "pngPreset",
    { image: { ...image, pngPreset: "default" } },
    { en: "Balanced PNG compression", ar: "ضغط PNG متوازن", es: "Compresión PNG equilibrada", fr: "Compression PNG équilibrée" },
  ],
  [
    "pngPreset",
    { image: { ...image, pngPreset: "best" } },
    { en: "Smallest PNG files", ar: "أصغر ملفات PNG", es: "Archivos PNG más pequeños", fr: "Fichiers PNG les plus petits" },
  ],
  ["sampleRate", { audio: { ...audio, sampleRate: 16_000 } }, { en: "16,000 Hz", ar: "16,000 هرتز", es: "16.000 Hz", fr: "16\u202f000 Hz" }],
  ["channels", { audio: { ...audio, channels: 1 } }, { en: "Mono", ar: "أحادي", es: "Mono", fr: "Mono" }],
  [
    "flacLevel",
    { audio: { ...audio, flacLevel: 8 } },
    { en: "FLAC level 8", ar: "مستوى FLAC \u20688\u2069", es: "Nivel de FLAC 8", fr: "Niveau FLAC 8" },
  ],
  ["auEncoding", { audio: { ...audio, auEncoding: "alaw" } }, { en: "A-law", ar: "A-law", es: "A-law", fr: "A-law" }],
  ["lossless", { image: { ...image, lossless: true } }, { en: "Lossless", ar: "بلا فقد", es: "Sin pérdida", fr: "Sans perte" }],
];

describe("the words of a setting that is not at its default", () => {
  it.each(WORDS)("name %s in every language", (id, values, said) => {
    for (const [lang, text] of Object.entries(said)) {
      expect(setParts(every, defaults(values), makeTranslator(lang as Lang)), lang).toEqual([{ id, text, said: text, set: true }]);
    }
  });

  it("are left out for settings at their defaults and for those that are not listed", () => {
    expect(setParts(every, defaults(), makeTranslator("en"))).toEqual([]);
    expect(setParts(["encoding"], defaults({ codec: "zstd" }), makeTranslator("en"))).toEqual([]);
  });
});
