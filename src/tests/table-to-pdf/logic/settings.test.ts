import { describe, expect, it } from "vitest";
import { captureOptions, parsePresets } from "../../../presets";
import { PDF_DEFAULTS } from "../fixtures";

const base = {
  codec: "gzip",
  zstdLevel: "3",
  rowGroupSize: "2000",
  image: { quality: 90, lossless: false, stripMetadata: true },
  pdf: { ...PDF_DEFAULTS, pageSize: "a4" as const, marginMm: 10, orientation: "portrait" as const, repeatHeader: false, sheets: "separate" as const },
};

describe("table PDF presets", () => {
  it("captures the table options with the page options", () => {
    expect(captureOptions({ ...base, target: "pdf" })).toEqual({
      kind: "pdf",
      pageSize: "a4",
      marginMm: 10,
      orientation: "portrait",
      repeatHeader: false,
      sheets: "separate",
    });
  });

  it("restores a preset saved before the table options existed with their defaults", () => {
    const stored = { id: "p", name: "Print", target: "pdf", options: { kind: "pdf", pageSize: "letter", marginMm: 5 } };
    expect(parsePresets({ presetsVersion: 1, presets: [stored] }).presets[0].options).toEqual({
      kind: "pdf",
      pageSize: "letter",
      marginMm: 5,
      orientation: "auto",
      repeatHeader: true,
      sheets: "combined",
    });
  });

  it("falls back to the defaults for a value it does not know", () => {
    const stored = {
      id: "p",
      name: "Print",
      target: "pdf",
      options: { kind: "pdf", pageSize: "a4", marginMm: 5, orientation: "sideways", repeatHeader: "yes", sheets: "merged" },
    };
    expect(parsePresets({ presetsVersion: 1, presets: [stored] }).presets[0].options).toMatchObject({
      orientation: "auto",
      repeatHeader: true,
      sheets: "combined",
    });
  });
});
