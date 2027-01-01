import { describe, expect, it } from "vitest";
import { MESSAGES, type Lang } from "./i18n";
import { CHECKS } from "./testing/locales";

const fold = (text: string) => text.toLocaleLowerCase().replace(/\s+/g, " ");
const found = (texts: Record<string, string>, phrases: string[]) =>
  Object.entries(texts).flatMap(([key, text]) => phrases.filter((phrase) => fold(text).includes(fold(phrase))).map((phrase) => `${key}: ${phrase}`));

describe("wording of the canvas items left out", () => {
  it("recognises a whole phrase, in any case, and not a part of one", () => {
    expect(found({ a: "This photo needs the Media bridge add-on", b: "Saved to your Downloads" }, CHECKS.en.leftOutPhrases)).toEqual([
      "a: Media bridge",
      "b: your downloads",
    ]);
    expect(found({ a: "The update note", b: "Media", c: "Save as ZIP", d: "Read the add-ons list and updates" }, CHECKS.en.leftOutPhrases)).toEqual([]);
  });

  it("lists the same eight phrases for every language", () => {
    expect(Object.keys(CHECKS).sort()).toEqual(Object.keys(MESSAGES).sort());
    for (const { leftOutPhrases } of Object.values(CHECKS)) expect(new Set(leftOutPhrases).size).toBe(8);
  });

  it.each(Object.keys(MESSAGES) as Lang[])("says none of them in %s, in its own words or in English", (lang) => {
    expect(Object.keys(MESSAGES[lang]).length).toBeGreaterThan(500);
    expect(found(MESSAGES[lang], [...CHECKS.en.leftOutPhrases, ...CHECKS[lang].leftOutPhrases])).toEqual([]);
  });
});
