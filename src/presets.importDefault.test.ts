import { describe, expect, it } from "vitest";
import { PRESETS_VERSION, applyPreset, parsePresets, type Preset } from "./presets";

const v1Fixture = {
  presetsVersion: 1,
  presets: [
    {
      id: "v1",
      name: "Old parquet",
      target: "parquet",
      options: { kind: "tabular", codec: "zstd", zstdLevel: 5, rowGroupSize: 2048 },
    },
  ],
};

const textParquet = { ...(v1Fixture.presets[0] as Preset), id: "t", name: "Text", allStringsDefault: true };
const stored = { ...textParquet, columnTypesDefault: "text" };

describe("preset import default", () => {
  it("loads a version 1 preset unchanged, with no import default", () => {
    const { presets, dropped, newer } = parsePresets(v1Fixture);
    expect({ dropped, newer }).toEqual({ dropped: 0, newer: false });
    expect(presets).toEqual(v1Fixture.presets);
    expect(presets[0]).not.toHaveProperty("allStringsDefault");
    expect(presets[0]).not.toHaveProperty("columnTypesDefault");
    expect(applyPreset(presets[0], ["parquet"])).not.toHaveProperty("columnTypesDefault");
  });

  it("round-trips the import default in version 2 and drops a malformed one", () => {
    expect(PRESETS_VERSION).toBe(3);
    expect(parsePresets({ presetsVersion: 2, presets: [textParquet] }).presets).toEqual([stored]);
    expect(parsePresets({ presetsVersion: 2, presets: [stored] }).presets).toEqual([stored]);
    const odd = { ...textParquet, allStringsDefault: "yes", columnTypesDefault: "sometimes" };
    const kept = parsePresets({ presetsVersion: 2, presets: [odd] }).presets[0];
    expect(kept).not.toHaveProperty("allStringsDefault");
    expect(kept).not.toHaveProperty("columnTypesDefault");
    expect(parsePresets({ presetsVersion: PRESETS_VERSION + 1, presets: [textParquet] }).newer).toBe(true);
  });

  it("returns the stored import default when the preset applies", () => {
    expect(applyPreset(textParquet as Preset, ["parquet"])).toEqual({
      ok: true,
      target: "parquet",
      options: textParquet.options,
      columnTypesDefault: "text",
    });
    expect(applyPreset(textParquet as Preset, ["csv"])).toEqual({ ok: false, problem: "target-not-offered" });
  });

  it("reads a preset saved with Auto as guessed, and a newer one by its own value", () => {
    const auto = { ...textParquet, allStringsDefault: false };
    expect(applyPreset(auto as Preset, ["parquet"])).toMatchObject({ columnTypesDefault: "guessed" });
    const byTarget = { ...auto, columnTypesDefault: "byTarget" };
    expect(applyPreset(byTarget as Preset, ["parquet"])).toMatchObject({ columnTypesDefault: "byTarget" });
    expect(parsePresets({ presetsVersion: 2, presets: [byTarget] }).presets).toEqual([byTarget]);
  });
});
