import { describe, expect, it } from "vitest";
import { reasonTitleKey } from "./beforeConvert";
import { MESSAGES, makeTranslator, type Lang, type TKey } from "./i18n";
import { reasonKey } from "./messages";
import { CHECKS } from "./testing/locales";

const sources = import.meta.glob<string>("../core/src/rich_content/reasons/*.rs", { query: "?raw", import: "default", eager: true });
const LANGS = Object.keys(MESSAGES) as Lang[];

const engineIds = Object.values(sources).flatMap((source) => [...source.matchAll(/^\s+\w+ = "([a-z0-9-]+)",\s*$/gm)].map((match) => match[1]));

const titleKeys = (lang: Lang) => Object.keys(MESSAGES[lang]).filter((key) => key.startsWith("reasonTitle"));

describe("reason short titles", () => {
  it("reads the engine's reason list", () => {
    expect(engineIds.length).toBeGreaterThan(200);
    expect(new Set(engineIds).size).toBe(engineIds.length);
    expect(engineIds.filter((id) => !(reasonKey(id) in MESSAGES.en))).toEqual([]);
  });

  it.each(LANGS)("has a title for every engine reason in %s", (lang) => {
    const table = MESSAGES[lang] as Record<string, string>;
    expect(engineIds.filter((id) => !table[reasonTitleKey(id)]?.trim())).toEqual([]);
  });

  it.each(LANGS)("has no title without an engine reason in %s", (lang) => {
    const known = new Set(engineIds.map(reasonTitleKey));
    expect(titleKeys(lang).filter((key) => !known.has(key))).toEqual([]);
  });

  it.each(LANGS.filter((lang) => lang !== "en"))("translates every title in %s instead of repeating the English", (lang) => {
    const table = MESSAGES[lang] as Record<string, string>;
    const english = MESSAGES.en as Record<string, string>;
    expect(titleKeys(lang).filter((key) => table[key] === english[key] && !CHECKS[lang].sameAsEnglish.includes(key))).toEqual([]);
  });

  it.each(LANGS)("keeps titles short, unpunctuated and free of unknown placeholders in %s", (lang) => {
    const t = makeTranslator(lang);
    const bad = titleKeys(lang).filter((key) => {
      const text = t(key as TKey, { count: 3 });
      return text.length > 64 || /[.{}|]/.test(text);
    });
    expect(bad).toEqual([]);
  });
});
