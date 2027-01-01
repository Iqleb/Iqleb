import { describe, expect, it } from "vitest";
import { MESSAGES } from "./i18n";

const { en, es, fr } = MESSAGES;

const XML_SAMPLES = new Set(["errorDetailDimensionOutsideGrid", "errorDetailDimensionReversed"]);

const USTED =
  /(?<!\p{L})(vuelva|int[ée]ntelo|elija|el[íi]jalo|compruebe|divida|abra|copie|c[óo]pielo|c[áa]mbiele|descargue|desc[áa]rguelo|descompr[íi]malo|convierta|d[ée]jelo|escriba|pueda)(?!\p{L})/iu;

function offenders(table: Record<string, string>, pattern: RegExp, allowed = new Set<string>()) {
  return Object.entries(table)
    .filter(([key, text]) => !allowed.has(key) && pattern.test(text))
    .map(([key]) => key);
}

describe("wording style inside one locale", () => {
  it("addresses the user as tú throughout Spanish", () => {
    expect(offenders(es, USTED)).toEqual([]);
  });

  it("writes the Spanish word for a preset once", () => {
    expect(offenders(es, /prepre/i)).toEqual([]);
  });

  it("writes the typographic apostrophe throughout English, except in the sentences the engine words", () => {
    const own = Object.fromEntries(Object.entries(en).filter(([key]) => !/^reason(?!Title)/.test(key)));
    expect(offenders(own, /\p{L}'\p{L}/u)).toEqual([]);
  });

  it("elides with the typographic apostrophe throughout French", () => {
    expect(offenders(fr, /\p{L}'\p{L}/u)).toEqual([]);
  });

  it("puts a narrow no-break space before French high punctuation and inside guillemets", () => {
    expect(offenders(fr, /[ \u00a0][:;?!»%]|«[ \u00a0]/u)).toEqual([]);
  });

  it("quotes with guillemets in Spanish and French", () => {
    expect(offenders(es, /"/, XML_SAMPLES)).toEqual([]);
    expect(offenders(fr, /"/, XML_SAMPLES)).toEqual([]);
  });
});
