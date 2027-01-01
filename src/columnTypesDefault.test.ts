import { describe, expect, it } from "vitest";
import {
  COLUMN_TYPES_DEFAULTS,
  GUESSED_INPUTS,
  TEXT_TARGETS,
  allTextFor,
  allTextForPath,
  isColumnTypesDefault,
  presetColumnTypes,
  storedColumnTypesDefault,
} from "./columnTypes";
import { ALL_TARGETS, TARGETS } from "./formats.generated";
import { captureImport } from "./presets";

describe("column types default per target", () => {
  it("offers three values, with the target rule first", () => {
    expect(COLUMN_TYPES_DEFAULTS).toEqual(["byTarget", "guessed", "text"]);
    expect(COLUMN_TYPES_DEFAULTS.every(isColumnTypesDefault)).toBe(true);
    expect(["auto", "", true, null, undefined].some(isColumnTypesDefault)).toBe(false);
  });

  it("names only formats the app knows as text targets and guessed inputs", () => {
    for (const id of TEXT_TARGETS) expect(ALL_TARGETS, id).toContain(id);
    for (const id of GUESSED_INPUTS) expect(Object.keys(TARGETS), id).toContain(id);
  });

  it.each(["csv", "tsv", "psv", "delimited-text"])("keeps every column as text for %s by default", (target) => {
    expect(allTextFor("byTarget", target)).toBe(true);
  });

  it.each(["parquet", "arrow", "avro", "orc", "xlsx", "ods", "jsonl", "json", "sqlite", "html", "markdown", ""])(
    "guesses types for %s by default",
    (target) => {
      expect(allTextFor("byTarget", target)).toBe(false);
    },
  );

  it("ignores the target for the two fixed values", () => {
    for (const target of ["csv", "parquet", "xlsx"]) {
      expect(allTextFor("text", target)).toBe(true);
      expect(allTextFor("guessed", target)).toBe(false);
    }
  });

  it("applies only to a path whose types are guessed", () => {
    expect(allTextForPath("text", "parquet", "/d/a.csv")).toBe(true);
    expect(allTextForPath("text", "parquet", "/d/A.TSV")).toBe(true);
    expect(allTextForPath("text", "parquet", "/d/a.csv.gz")).toBe(true);
    expect(allTextForPath("byTarget", "csv", "/d/a.fwf")).toBe(true);
    expect(allTextForPath("byTarget", "csv", "/d/a.dat")).toBe(true);
    expect(allTextForPath("byTarget", "parquet", "/d/a.csv")).toBe(false);
    expect(allTextForPath("text", "csv", "/d/a.parquet")).toBe(false);
    expect(allTextForPath("text", "csv", "/d/a.xlsx")).toBe(false);
  });
});

describe("column types default migration", () => {
  it("turns a saved all-text opt-in into Text and anything else into the target rule", () => {
    expect(storedColumnTypesDefault({ allStringsDefault: true })).toBe("text");
    expect(storedColumnTypesDefault({ allStringsDefault: false })).toBe("byTarget");
    expect(storedColumnTypesDefault({})).toBe("byTarget");
    expect(storedColumnTypesDefault({ allStringsDefault: "true" })).toBe("byTarget");
  });

  it("prefers the new value over the older flag, and ignores a value it does not know", () => {
    expect(storedColumnTypesDefault({ columnTypesDefault: "guessed", allStringsDefault: true })).toBe("guessed");
    expect(storedColumnTypesDefault({ columnTypesDefault: "byTarget", allStringsDefault: true })).toBe("byTarget");
    expect(storedColumnTypesDefault({ columnTypesDefault: "auto", allStringsDefault: true })).toBe("text");
    expect(storedColumnTypesDefault({ columnTypesDefault: 1 })).toBe("byTarget");
  });
});

describe("column types default in a preset", () => {
  it("reads an older preset by the meaning it was saved with", () => {
    expect(presetColumnTypes({ allStringsDefault: true })).toBe("text");
    expect(presetColumnTypes({ allStringsDefault: false })).toBe("guessed");
    expect(presetColumnTypes({})).toBeUndefined();
    expect(presetColumnTypes({ allStringsDefault: "yes" })).toBeUndefined();
    expect(presetColumnTypes({ columnTypesDefault: "byTarget", allStringsDefault: true })).toBe("byTarget");
  });

  it("stores the value with the older flag beside it, for tabular targets only", () => {
    expect(captureImport("parquet", "byTarget")).toEqual({ columnTypesDefault: "byTarget", allStringsDefault: false });
    expect(captureImport("tsv", "text")).toEqual({ columnTypesDefault: "text", allStringsDefault: true });
    expect(captureImport("png", "text")).toEqual({});
  });
});
