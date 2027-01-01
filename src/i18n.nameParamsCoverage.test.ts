import { expect, it } from "vitest";
import { MESSAGES } from "./i18n";
import { NAME_PARAMS } from "./names";

const NOT_NAMES = new Set([
  "detail", "from", "to", "fromFamily", "toFamily", "format", "expected", "index", "count", "rows", "value",
  "columns", "row", "size", "length", "expanded", "limit", "given", "datatype", "code", "stage", "option",
  "marker", "place", "otherMarker", "total", "cap", "ceiling", "quality", "dim", "gridColumns", "gridRows", "record",
  "bytes", "level", "found", "line", "innerMessage", "col", "wrapper", "codec", "bits", "measure", "cells", "sizeLimit",
  "cellLimit", "width", "height", "maxDimension", "maxAlloc", "wanted", "atKind", "atNumber", "class",
  "rowId", "byte", "offset", "unit", "number", "color", "variant", "page", "actual", "extension",
  "pageLimit", "closingLine", "encoding", "declared", "noun", "advice", "requiredMib", "limitMib",
  "kinds", "rate", "min", "max", "samples", "channels", "kbps", "duration", "held", "setting",
  "kind", "open", "reason", "chunks", "rowGroup", "rowGroups", "limitChunks", "maxChunks", "suggestMib", "text", "root", "chunk", "position",
  "firstLine", "firstFound", "actualRows", "actualColumns", "expectedRows", "expectedColumns",
]);

it("classifies every placeholder of every error template as a name or a non-name", () => {
  const unclassified = new Set<string>();
  for (const messages of Object.values(MESSAGES)) {
    for (const [key, text] of Object.entries(messages)) {
      if (!/^error(Body|Detail|Foreign)/.test(key)) continue;
      for (const [, name] of text.matchAll(/\{(\w+)\}/g)) {
        if (!(NAME_PARAMS as readonly string[]).includes(name) && !NOT_NAMES.has(name)) unclassified.add(name);
      }
    }
  }
  expect([...unclassified]).toEqual([]);
});

it("keeps the name and non-name sets disjoint", () => {
  expect(NAME_PARAMS.filter((name) => NOT_NAMES.has(name))).toEqual([]);
});
