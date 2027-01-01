import { describe, expect, it } from "vitest";
import { MESSAGES, type Lang } from "./i18n";
import { CHECKS } from "./testing/locales";

const sources = import.meta.glob<string>(["./**/*.{ts,tsx,css}", "./locales/en/**/*.json", "!./locales/en/checks.json", "!./**/*.test.{ts,tsx}", "!./testing/**"], {
  query: "?raw",
  import: "default",
  eager: true,
});

const RETIRED = /nothing\s+was\s+written|(?<!\.)prototype(?!Of)/i;
const LANGS = Object.keys(MESSAGES) as Lang[];

describe("wording for a run that saved nothing", () => {
  it("recognises both retired phrases but not a property access", () => {
    for (const text of ["Nothing was written to that path.", "so nothing was written", "nothing\u00a0was  written", "This prototype", "Prototypes", "prototypeBanner", "isPrototype"]) {
      expect(RETIRED.test(text), text).toBe(true);
    }
    for (const text of ["HTMLElement.prototype.focus", "Object.getPrototypeOf(x)", "isPrototypeOf", "All rows written", "No new file was saved"]) {
      expect(RETIRED.test(text), text).toBe(false);
    }
  });

  it.each(LANGS)("says in %s that no new file was saved, stopped or failed", (lang) => {
    const { stopped, sentence } = CHECKS[lang].savedNothing;
    expect(MESSAGES[lang].nothingWritten).toBe(sentence);
    expect(MESSAGES[lang].stoppedLine.replace(sentence, "").trim()).toBe(stopped);
  });

  it.each(LANGS)("uses no retired phrase in any %s message", (lang) => {
    expect(Object.keys(MESSAGES[lang]).length).toBeGreaterThan(500);
    const retired = new RegExp(CHECKS[lang].savedNothing.retired, "i");
    const found = Object.entries(MESSAGES[lang]).filter(([, text]) => RETIRED.test(text) || retired.test(text));
    expect(found.map(([key]) => key)).toEqual([]);
  });

  it("uses no retired phrase in a product source file", () => {
    expect(Object.keys(sources)).toContain("./locales/en/stage.json");
    expect(Object.keys(sources)).toContain("./components/bar/ActionBar.tsx");
    expect(Object.entries(sources).filter(([, text]) => RETIRED.test(text)).map(([path]) => path)).toEqual([]);
  });
});
