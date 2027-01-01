import { describe, expect, it } from "vitest";
import { CHECKS, CODES } from "../testing/locales";
import { en, LANGUAGES, MESSAGES } from "./index";

const files = Object.entries(import.meta.glob<Record<string, string>>("./*/**/*.json", { eager: true, import: "default" })).map(([path, content]) => {
  const [, lang, ...rest] = path.split("/");
  return { lang, file: rest.join("/"), content };
});
const messageFiles = (lang: string) => files.filter((entry) => entry.lang === lang && !["meta.json", "checks.json"].includes(entry.file));
const shape = (lang: string) => Object.fromEntries(messageFiles(lang).map(({ file, content }) => [file, Object.keys(content).sort()]));

describe("the language folders", () => {
  it("lists English first and the others by code", () => {
    expect(CODES).toEqual(["en", ...CODES.filter((code) => code !== "en").sort()]);
    expect(CODES).toEqual(expect.arrayContaining(["ar", "es", "fr"]));
  });

  it("keeps the direction and the number and date formats of the first languages", () => {
    expect(LANGUAGES.en).toEqual({ label: "English", dir: "ltr", numberTag: "en-US", dateTag: "en-GB", fullStop: ".", capitalNouns: false });
    expect(LANGUAGES.ar).toEqual({ label: "العربية", dir: "rtl", numberTag: "ar-u-nu-latn", dateTag: "ar-u-nu-latn", fullStop: ".", capitalNouns: false });
    expect(LANGUAGES.es).toEqual({ label: "Español", dir: "ltr", numberTag: "es", dateTag: "es", fullStop: ".", capitalNouns: false });
    expect(LANGUAGES.fr).toEqual({ label: "Français", dir: "ltr", numberTag: "fr", dateTag: "fr", fullStop: ".", capitalNouns: false });
  });

  it("writes nouns with a capital in German only", () => {
    expect(CODES.filter((lang) => LANGUAGES[lang].capitalNouns)).toEqual(["de"]);
  });

  it("puts every English file in the English table, and no key in two files", () => {
    const keys = messageFiles("en").flatMap(({ content }) => Object.keys(content));
    expect(new Set(keys).size).toBe(keys.length);
    expect(Object.keys(en).sort()).toEqual(keys.sort());
  });

  it.each(CODES)("has the files and keys of English in %s, each with a text", (lang) => {
    expect(shape(lang)).toEqual(shape("en"));
    expect(Object.entries(MESSAGES[lang]).filter(([, text]) => typeof text !== "string" || !text.trim())).toEqual([]);
  });

  it.each(CODES)("describes %s with the same fields as English", (lang) => {
    expect(Object.keys(LANGUAGES[lang]).sort()).toEqual(Object.keys(LANGUAGES.en).sort());
    expect(["ltr", "rtl"]).toContain(LANGUAGES[lang].dir);
    expect(Object.keys(CHECKS[lang] ?? {}).sort()).toEqual(Object.keys(CHECKS.en).sort());
  });
});
