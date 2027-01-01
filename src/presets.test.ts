import { describe, expect, it } from "vitest";
import {
  PRESETS_VERSION,
  applyPreset,
  captureOptions,
  checkPresetName,
  parsePresets,
  presetProblem,
  type Preset,
} from "./presets";

const image = { quality: 80, lossless: false, stripMetadata: true };
const pdf = { pageSize: "a4" as const, marginMm: 10, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const };
const parquet: Preset = {
  id: "a",
  name: "Parquet",
  target: "parquet",
  options: { kind: "tabular", codec: "zstd", zstdLevel: 5, rowGroupSize: 2048 },
};

describe("captureOptions", () => {
  it("keeps only the options of the target's family", () => {
    const base = { codec: "gzip", zstdLevel: "3", rowGroupSize: "2000", image, pdf };
    expect(captureOptions({ ...base, target: "csv" }).kind).toBe("tabular");
    expect(captureOptions({ ...base, target: "png" }).kind).toBe("image");
    expect(captureOptions({ ...base, target: "docx" })).toEqual({ kind: "none" });
  });

  it("drops lossless for targets that cannot encode it", () => {
    const options = captureOptions({
      target: "jpg",
      codec: "snappy",
      zstdLevel: "3",
      rowGroupSize: "2000",
      image: { ...image, lossless: true },
      pdf,
    });
    expect(options).toMatchObject({ kind: "image", lossless: false });
  });
});

describe("presetProblem and applyPreset", () => {
  it("accepts a valid preset offered for the open file", () => {
    expect(presetProblem(parquet)).toBeNull();
    expect(applyPreset(parquet, ["parquet", "csv"])).toMatchObject({ ok: true, target: "parquet" });
  });

  it("explains a target the version no longer ships", () => {
    expect(applyPreset({ ...parquet, target: "gone" }, ["parquet"])).toEqual({
      ok: false,
      problem: "target-removed",
    });
  });

  it("refuses tabular options on an image target", () => {
    expect(applyPreset({ ...parquet, target: "png" }, ["png"])).toEqual({
      ok: false,
      problem: "options-mismatch",
    });
  });

  it("refuses a target the selected files cannot produce", () => {
    expect(applyPreset(parquet, ["csv"])).toEqual({ ok: false, problem: "target-not-offered" });
  });
});

describe("checkPresetName", () => {
  it("rejects blank and duplicate names but allows keeping one's own", () => {
    expect(checkPresetName("  ", [parquet])).toBe("empty");
    expect(checkPresetName("parquet", [parquet])).toBe("taken");
    expect(checkPresetName("parquet", [parquet], "a")).toBeNull();
  });
});

describe("parsePresets", () => {
  it("returns nothing for settings saved before presets existed", () => {
    expect(parsePresets({ target: "csv" })).toEqual({ presets: [], dropped: 0, newer: false });
  });

  it("skips malformed and duplicate records and counts them", () => {
    const parsed = parsePresets({
      presetsVersion: 1,
      presets: [
        parquet,
        { ...parquet, id: "b" },
        { id: "c", name: "x", target: "csv", options: { kind: "tabular", codec: "bogus" } },
        "nonsense",
        { id: "d", name: " ", target: "csv", options: { kind: "none" } },
      ],
    });
    expect(parsed.presets).toEqual([parquet]);
    expect(parsed.dropped).toBe(4);
  });

  it("clamps out-of-range numbers", () => {
    const [preset] = parsePresets({
      presets: [{ ...parquet, options: { ...parquet.options, zstdLevel: 9999, rowGroupSize: -1 } }],
    }).presets;
    expect(preset.options).toMatchObject({ kind: "tabular" });
    expect((preset.options as { zstdLevel: number }).zstdLevel).toBeLessThan(9999);
  });

  it("leaves presets from a newer version alone", () => {
    expect(parsePresets({ presetsVersion: PRESETS_VERSION + 1, presets: [parquet] })).toEqual({
      presets: [],
      dropped: 0,
      newer: true,
    });
  });

  it("reports a non-array presets value as one unreadable record", () => {
    expect(parsePresets({ presets: "oops" }).dropped).toBe(1);
  });
});
