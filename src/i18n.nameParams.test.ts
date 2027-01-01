import { describe, expect, it } from "vitest";
import { errorBody, makeTranslator } from "./i18n";
import { CODES } from "./testing/locales";

const RLO = String.fromCharCode(0x202e);
const bad = (label: string) => `${label}${RLO}x`;
const shown = (label: string) => `${label}<U+202E>x`;

const CASES: { kind: string; fields: Record<string, string>; names: string[] }[] = [
  { kind: "output-missing", fields: { file: bad("f"), folder: bad("d") }, names: ["f", "d"] },
  { kind: "fanout-truncated", fields: { dir: bad("d"), total: "9000", cap: "2000" }, names: ["d"] },
  { kind: "sheet-not-found", fields: { name: "Q1", available: `${bad("a")}, ${bad("b")}`, path: "/d/a.xlsx" }, names: ["a", "b"] },
  { kind: "table-not-found", fields: { name: "Q1", available: `${bad("a")}, ${bad("b")}`, path: "/d/a.db" }, names: ["a", "b"] },
  {
    kind: "map-key-collision",
    fields: { path: "/d/a.avro", column: bad("c"), entry: bad("e"), key: bad("k") },
    names: ["c", "e", "k"],
  },
  { kind: "unsupported-parquet-column", fields: { path: "/d/a.parquet", column: bad("c"), datatype: "Null" }, names: ["c"] },
  { kind: "unsupported-arrow-column", fields: { path: "/d/a.arrow", column: bad("c"), datatype: "Null" }, names: ["c"] },
  { kind: "schema-too-deep", fields: { path: "/d/a.parquet", column: bad("c"), limit: "64" }, names: ["c"] },
  {
    kind: "invalid-data",
    fields: { path: bad("p"), expected: "x", expectedTag: "tabular-data", detail: "x", detailTag: "sheet-is-empty", sheet: bad("s") },
    names: ["p", "s"],
  },
  {
    kind: "invalid-data",
    fields: { path: "/d", expected: "x", expectedTag: "tabular-data", detail: "x", detailTag: "no-sheet-holds-cells", sheets: bad("s") },
    names: ["s"],
  },
  {
    kind: "invalid-data",
    fields: { path: "/d", expected: "x", expectedTag: "tabular-data", detail: "x", detailTag: "table-has-no-columns", table: bad("t") },
    names: ["t"],
  },
  { kind: "duplicate-column", fields: { name: bad("n"), path: "/d" }, names: ["n"] },
];

describe("name parameters in error bodies", () => {
  for (const lang of CODES) {
    const t = makeTranslator(lang);
    for (const { kind, fields, names } of CASES) {
      it(`${lang} ${kind} shows a bidirectional control as written`, () => {
        const text = errorBody(t, { kind, message: "m", fields });
        expect(text).not.toBe("m");
        expect(text).not.toContain(RLO);
        for (const name of names) expect(text).toContain(shown(name));
      });
    }
  }

  it("leaves counts untouched", () => {
    const text = errorBody(makeTranslator("en"), {
      kind: "fanout-truncated",
      message: "m",
      fields: { dir: "/d", total: "9000", cap: "2000" },
    });
    expect(text).toContain("9000");
    expect(text).toContain("2000");
  });
});
