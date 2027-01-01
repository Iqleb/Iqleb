import { describe, expect, it } from "vitest";
import { errorBody, makeTranslator, MESSAGES } from "./i18n";

const LRI = "⁦";
const PDI = "⁩";
const RLI = "\u2067";
const FSI = "\u2068";
const RLM = "\u200f";
const ISOLATED_PARAMS = ["path", "name", "column", "dir", "key"];
const NOT_USER_TEXT = new Set([
  "actual", "advice", "allowed", "atKind", "atNumber", "bar", "bits", "byte", "cap", "ceiling", "cellLimit",
  "cells", "channels", "chunks", "class", "closingLine", "code", "codec", "col", "color",
  "columns", "construct", "count", "declared", "detail", "done", "encoding", "expanded", "expected",
  "first", "format", "from", "fromFamily", "gridColumns", "gridRows", "height", "index", "innerMessage",
  "items", "kbps", "kind", "kinds", "last", "length", "level", "limit", "limitChunks", "limitMib", "line",
  "low", "place", "field", "marker", "max", "maxAlloc", "maxChunks", "maxDimension", "measure", "min", "noun", "number",
  "offset", "open", "option", "otherMarker", "page", "pageLimit", "pages", "percent", "pictures", "pixels",
  "position", "quality", "rate", "reason", "record", "requiredMib", "root", "route", "row", "rowGroup",
  "rowGroups", "rowId", "rows", "samples", "setting", "size", "sizeLimit", "stage", "streams", "target",
  "time", "times", "to", "toFamily", "total", "type", "unit", "variant", "version", "date", "wanted", "width",
  "wrapper",
]);

function unisolatedPlaceholders(text: string): string[] {
  const found: string[] = [];
  let depth = 0;
  for (let at = 0; at < text.length; at++) {
    const char = text[at];
    if (char === LRI || char === RLI || char === FSI) depth++;
    else if (char === PDI) depth--;
    else if (depth === 0) {
      const name = /^\{(\w+)\}/.exec(text.slice(at))?.[1];
      if (name !== undefined && !NOT_USER_TEXT.has(name)) found.push(name);
    }
  }
  return found;
}

const PLURAL_FORMS = /(?:^|\|)(?:zero|one|two|few|many|other) /;
const ISOLATED_OR_COUNT = new RegExp(`[${LRI}${RLI}${FSI}][^${PDI}]*${PDI}|\\{count\\}`, "g");
const startsLatin = (text: string) =>
  text.split(PLURAL_FORMS).some((form) => /^[^\p{L}{]*(?:\{|\p{Script=Latin})/u.test(form.replace(ISOLATED_OR_COUNT, "")));

describe("Arabic file-name isolation", () => {
  it("keeps every size in a left-to-right isolate, so the width stays before the height", () => {
    const isolated = new RegExp(`[${LRI}${FSI}][^${PDI}]*${PDI}`, "g");
    const open = Object.entries(MESSAGES.ar).filter(([, text]) => /\}\s*×\s*\{/.test(text.replace(isolated, "")));
    expect(open.map(([key]) => key)).toEqual([]);
  });

  it("wraps every file-name placeholder of every error template in a bidi isolate", () => {
    const bad: string[] = [];
    for (const [key, text] of Object.entries(MESSAGES.ar)) {
      if (!/^error(Body|Detail)/.test(key)) continue;
      for (const name of ISOLATED_PARAMS) {
        const placeholder = `{${name}}`;
        let from = text.indexOf(placeholder);
        while (from !== -1) {
          const before = text.slice(from - 1, from);
          const after = text.slice(from + placeholder.length, from + placeholder.length + 1);
          if (before !== LRI || after !== PDI) bad.push(`${key}:${name}`);
          from = text.indexOf(placeholder, from + 1);
        }
      }
    }
    expect(bad).toEqual([]);
  });

  it("isolates every placeholder that can hold user text in every Arabic message", () => {
    const bad = Object.entries(MESSAGES.ar).flatMap(([key, text]) =>
      unisolatedPlaceholders(text).map((name) => `${key}:${name}`),
    );
    expect(bad).toEqual([]);
  });

  it("starts no notice or reason with a Latin word outside an isolate", () => {
    const bad = Object.entries(MESSAGES.ar).filter(([key, text]) => /^(notice|reason)/.test(key) && startsLatin(text));
    expect(bad.map(([key]) => key)).toEqual([]);
  });

  it("uses isolates instead of RLM marks throughout Arabic", () => {
    const bad = Object.entries(MESSAGES.ar).filter(([, text]) => text.includes(RLM));
    expect(bad.map(([key]) => key)).toEqual([]);
  });

  it("renders an absolute path between isolates", () => {
    const t = makeTranslator("ar");
    const body = errorBody(t, {
      kind: "io",
      message: "ENGLISH",
      fields: { path: "/home/user/data.csv", detail: "x", detailTag: "foreign" },
    });
    expect(body).toContain(`'${LRI}/home/user/data.csv${PDI}'`);
  });

  it("isolates the names in the dragged files and the announcements with FSI and PDI", () => {
    for (const key of ["dragOpenOne", "dragOpenFolder", "saidConverted", "saidUnread", "saidOpened", "saidOpenedFile"] as const)
      expect(MESSAGES.ar[key], key).toContain(`${FSI}{name}${PDI}`);
    for (const key of ["planSaidKind", "planSaidKindSkipped"] as const) expect(MESSAGES.ar[key], key).toContain(`${FSI}{kind}${PDI}`);
  });
});
