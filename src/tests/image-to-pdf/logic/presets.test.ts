import { describe, expect, it } from "vitest";
import { captureOptions, parsePresets, type Preset } from "../../../presets";

const base = {
  codec: "gzip",
  zstdLevel: "3",
  rowGroupSize: "2000",
  image: { quality: 80, lossless: false, stripMetadata: true },
  pdf: { pageSize: "a4" as const, marginMm: 10, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const },
};

describe("PDF presets", () => {
  it("captures the page size and margin for a pdf target", () => {
    expect(captureOptions({ ...base, target: "pdf" })).toEqual({ kind: "pdf", pageSize: "a4", marginMm: 10, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const });
  });

  it("restores a saved PDF preset with its margin clamped", () => {
    const saved: Preset = {
      id: "p",
      name: "Print",
      target: "pdf",
      options: { kind: "pdf", pageSize: "letter", marginMm: 80, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const },
    };
    const [restored] = parsePresets({ presetsVersion: 1, presets: [saved] }).presets;
    expect(restored.options).toEqual({ kind: "pdf", pageSize: "letter", marginMm: 50, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const });
  });

  it("drops a saved PDF preset with an unknown page size", () => {
    const unknown = { id: "p", name: "Print", target: "pdf", options: { kind: "pdf", pageSize: "tabloid", marginMm: 5 } };
    expect(parsePresets({ presetsVersion: 1, presets: [unknown] })).toMatchObject({ presets: [], dropped: 1 });
  });
});
