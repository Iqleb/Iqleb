import { describe, expect, it } from "vitest";
import {
  PRESETS_VERSION,
  applyPreset,
  captureColumnSchema,
  captureImport,
  parsePresets,
  type Preset,
} from "./presets";

const baseParquet: Preset = {
  id: "p1",
  name: "Parquet",
  target: "parquet",
  options: { kind: "tabular", codec: "zstd", zstdLevel: 5, rowGroupSize: 2048 },
};

describe("preset columnSchema", () => {
  it("uses preset version 3 and treats version 4 as newer", () => {
    expect(PRESETS_VERSION).toBe(3);
    expect(parsePresets({ presetsVersion: 4, presets: [baseParquet] })).toEqual({
      presets: [],
      dropped: 0,
      newer: true,
    });
  });

  it("captures columnSchema only for delimited-text conversions with overrides", () => {
    expect(
      captureColumnSchema("parquet", "csv", [
        { name: "id", readAs: "int64" },
        { name: "day", readAs: "date32" },
      ]),
    ).toEqual({
      version: 1,
      columns: { id: "int64", day: "date32" },
    });
    expect(captureColumnSchema("xlsx", "tsv", [{ name: "flag", readAs: "boolean" }])).toEqual({
      version: 1,
      columns: { flag: "boolean" },
    });
    expect(captureColumnSchema("parquet", "csv", [])).toBeUndefined();
    expect(captureColumnSchema("parquet", "parquet", [{ name: "id", readAs: "int64" }])).toBeUndefined();
    expect(captureColumnSchema("png", "csv", [{ name: "id", readAs: "int64" }])).toBeUndefined();
  });

  it("captures columnSchema and import defaults for delimited-to-csv conversions", () => {
    for (const format of ["tsv", "psv", "txt", "fwf"]) {
      expect(captureColumnSchema("csv", format, [{ name: "id", readAs: "int64" }])).toEqual({
        version: 1,
        columns: { id: "int64" },
      });
    }
    expect(captureImport("csv", "text")).toEqual({ columnTypesDefault: "text", allStringsDefault: true });
  });

  it("loads v2 presets unchanged alongside valid v3 columnSchema", () => {
    const v2 = {
      presetsVersion: 2,
      presets: [{ ...baseParquet, id: "p2", name: "Text", allStringsDefault: true, columnTypesDefault: "text" }],
    };
    const v3 = {
      presetsVersion: 3,
      presets: [
        {
          ...baseParquet,
          id: "p3",
          name: "Typed",
          allStringsDefault: false,
          columnTypesDefault: "guessed",
          columnSchema: {
            version: 1,
            columns: {
              a: "text",
              b: "int64",
              c: "float64",
              d: "boolean",
              e: "date32",
              f: "timestamp",
            },
          },
        },
      ],
    };

    expect(parsePresets(v2)).toEqual({
      presets: [{ ...baseParquet, id: "p2", name: "Text", allStringsDefault: true, columnTypesDefault: "text" }],
      dropped: 0,
      newer: false,
    });
    expect(parsePresets(v3)).toEqual({
      presets: v3.presets,
      dropped: 0,
      newer: false,
    });
  });

  it("drops malformed columnSchema cleanly while keeping valid preset settings", () => {
    const cases: unknown[] = [
      "bad",
      null,
      [],
      { version: 2, columns: { id: "int64" } },
      { version: 1, columns: [] },
      { version: 1, columns: {} },
      { version: 1, columns: { "": "int64" } },
      { version: 1, columns: { id: "bigint" } },
      { version: 1, columns: { id: "int64", bad: 42 } },
    ];
    for (const columnSchema of cases) {
      const parsed = parsePresets({
        presetsVersion: 3,
        presets: [{ ...baseParquet, columnTypesDefault: "guessed", columnSchema }],
      });
      expect(parsed.dropped).toBe(0);
      expect(parsed.presets).toHaveLength(1);
      expect(parsed.presets[0]).toMatchObject({ ...baseParquet, columnTypesDefault: "guessed" });
      expect(parsed.presets[0]).not.toHaveProperty("columnSchema");
    }
  });

  it("returns columnSchema from applyPreset only when present", () => {
    const schema = { version: 1 as const, columns: { id: "int64" as const } };
    expect(applyPreset(baseParquet, ["parquet"])).not.toHaveProperty("columnSchema");
    expect(applyPreset({ ...baseParquet, columnSchema: schema }, ["parquet"])).toEqual({
      ok: true,
      target: "parquet",
      options: baseParquet.options,
      columnSchema: schema,
    });
  });
});
