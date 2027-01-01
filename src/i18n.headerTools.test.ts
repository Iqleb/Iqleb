import { describe, expect, it } from "vitest";
import { LANGS, MESSAGES, makeTranslator } from "./i18n";

const KEYS = [
  "more",
  "copyFileName",
  "removeFromList",
  "copiedFileName",
  "copyFileNameFailed",
  "removedFromList",
  "openWith",
  "openWithDefault",
  "openWithChoose",
  "openWithFootResult",
  "openWithFootSource",
] as const;

const NAMED = ["removedFromList", "openWithFootResult", "openWithFootSource"] as const;

describe("stage header tools wording", () => {
  it("reads as designed in English", () => {
    const t = makeTranslator("en");
    expect(KEYS.map((key) => t(key, { name: "orders.csv" }))).toEqual([
      "More",
      "Copy the file name",
      "Remove from the list",
      "Copied the file name",
      "Couldn’t copy the file name",
      "Removed orders.csv",
      "Open with",
      "Default app",
      "Choose another app…",
      "Opens the result, orders.csv, in another app. Iqleb doesn’t change it.",
      "Opens the original, orders.csv, in another app. Iqleb doesn’t change it.",
    ]);
  });

  it.each(LANGS.map(({ code }) => code))("is translated and names no platform in %s", (lang) => {
    for (const key of KEYS) {
      const text = MESSAGES[lang][key];
      expect(text.trim(), key).not.toBe("");
      expect(text, key).not.toMatch(/\bPC\b|Explorer|Windows|Finder|Linux/i);
      if (lang !== "en" && key !== "more") expect(text, key).not.toBe(MESSAGES.en[key]);
    }
    expect(new Set(KEYS.map((key) => MESSAGES[lang][key])).size).toBe(KEYS.length);
  });

  it.each(LANGS.map(({ code }) => code))("carries the file name exactly once in %s", (lang) => {
    for (const key of NAMED) expect(MESSAGES[lang][key].split("{name}"), key).toHaveLength(2);
    for (const key of KEYS.filter((key) => !NAMED.includes(key as (typeof NAMED)[number]))) {
      expect(MESSAGES[lang][key], key).not.toContain("{");
    }
  });

  it("isolates the file name from the Arabic sentence around it", () => {
    for (const key of NAMED) expect(MESSAGES.ar[key], key).toContain("\u2068{name}\u2069");
    expect(MESSAGES.ar.errorBodySourceMissing).toContain("\u2068{file}\u2069");
    expect(MESSAGES.ar.errorBodySourceMissing).toContain("\u2068{folder}\u2069");
  });
});
