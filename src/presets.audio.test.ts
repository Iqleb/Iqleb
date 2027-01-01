import { describe, expect, it } from "vitest";
import { applyPreset, captureOptions, parsePresets, presetProblem, type Preset } from "./presets";

const base = {
  codec: "snappy",
  zstdLevel: "3",
  rowGroupSize: "2000",
  image: { quality: 80, lossless: false, stripMetadata: true },
  pdf: { pageSize: "original" as const, marginMm: 0, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const },
  audio: { sampleRate: 48_000, channels: 1, flacLevel: 8, quality: "high" as const, auEncoding: "alaw" as const },
};

describe("audio presets", () => {
  it("capture only the options the target declares", () => {
    expect(captureOptions({ ...base, target: "flac" })).toEqual({
      kind: "audio",
      sampleRate: 48_000,
      channels: 1,
      flacLevel: 8,
      quality: null,
      auEncoding: null,
    });
    expect(captureOptions({ ...base, target: "wav" })).toMatchObject({ kind: "audio", flacLevel: null });
    expect(captureOptions({ ...base, target: "au" })).toEqual({
      kind: "audio",
      sampleRate: null,
      channels: null,
      flacLevel: null,
      quality: null,
      auEncoding: "alaw",
    });
  });

  it("round-trip through settings and drop values the controls do not offer", () => {
    const saved = { id: "a", name: "Mono FLAC", target: "flac", options: captureOptions({ ...base, target: "flac" }) };
    expect(parsePresets({ presetsVersion: 1, presets: [saved] }).presets).toEqual([saved]);
    const odd = { ...saved, options: { kind: "audio", sampleRate: 12_345, channels: 6, flacLevel: 9, quality: "best", auEncoding: "adpcm" } };
    expect(parsePresets({ presetsVersion: 1, presets: [odd] }).presets[0].options).toEqual({
      kind: "audio",
      sampleRate: null,
      channels: null,
      flacLevel: null,
      quality: null,
      auEncoding: null,
    });
  });

  it("round-trip an AU encoding", () => {
    const saved = { id: "d", name: "Phone AU", target: "au", options: captureOptions({ ...base, target: "au" }) };
    expect(parsePresets({ presetsVersion: 1, presets: [saved] }).presets).toEqual([saved]);
  });

  it("still apply a preset saved for an audio target before audio options existed", () => {
    const legacy: Preset = { id: "b", name: "To WAV", target: "wav", options: { kind: "none" } };
    expect(presetProblem(legacy)).toBeNull();
    expect(applyPreset(legacy, ["wav", "aiff", "flac"])).toMatchObject({ ok: true, target: "wav" });
  });

  it("refuse audio options on a target of another family", () => {
    const wrong: Preset = { id: "c", name: "Odd", target: "csv", options: captureOptions({ ...base, target: "flac" }) };
    expect(presetProblem(wrong)).toBe("options-mismatch");
  });
});
