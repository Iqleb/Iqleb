import { describe, expect, it } from "vitest";
import { audioControlsFor, isAudioTarget, needsAudioChoice } from "./formats";
import { DEFAULT_AUDIO_OPTIONS, audioArgs } from "./state";

describe("audio route options", () => {
  it("declare sample rate and channels for every audio target and a level only for FLAC", () => {
    expect(audioControlsFor("wav")).toEqual(["sampleRate", "channels"]);
    expect(audioControlsFor("aiff")).toEqual(["sampleRate", "channels"]);
    expect(audioControlsFor("flac")).toEqual(["sampleRate", "channels", "flacLevel"]);
    expect(audioControlsFor("au")).toEqual(["auEncoding"]);
    expect(audioControlsFor("caf")).toEqual([]);
    expect(audioControlsFor("parquet")).toEqual([]);
    expect(audioControlsFor("constructor")).toEqual([]);
    expect(["wav", "aiff", "flac", "caf", "au"].every(isAudioTarget)).toBe(true);
    expect(isAudioTarget("png")).toBe(false);
  });

  it("send only the options the target declares", () => {
    const chosen = { sampleRate: 22_050, channels: 2, flacLevel: 3, quality: "small" as const, auEncoding: "mulaw" as const };
    expect(audioArgs(chosen, audioControlsFor("wav"))).toEqual({
      sampleRate: 22_050,
      channels: 2,
      flacLevel: null,
      quality: null,
      auEncoding: null,
    });
    expect(audioArgs(chosen, audioControlsFor("au"))).toEqual({
      sampleRate: null,
      channels: null,
      flacLevel: null,
      quality: null,
      auEncoding: "mulaw",
    });
    expect(audioArgs(chosen, [])).toEqual({
      sampleRate: null,
      channels: null,
      flacLevel: null,
      quality: null,
      auEncoding: null,
    });
  });

  it("offer same-format output only with an explicit option", () => {
    expect(needsAudioChoice("a.wav", "wav", "wav", DEFAULT_AUDIO_OPTIONS)).toBe(true);
    expect(needsAudioChoice("a.wav", "wav", "wav", { ...DEFAULT_AUDIO_OPTIONS, channels: 1 })).toBe(false);
    expect(needsAudioChoice("a.flac", "flac", "flac", { ...DEFAULT_AUDIO_OPTIONS, flacLevel: 0 })).toBe(false);
    expect(needsAudioChoice("a.wav", "wav", "wav", { ...DEFAULT_AUDIO_OPTIONS, flacLevel: 0 })).toBe(true);
    expect(needsAudioChoice("a.au", "au", "au", DEFAULT_AUDIO_OPTIONS)).toBe(true);
    expect(needsAudioChoice("a.au", "au", "au", { ...DEFAULT_AUDIO_OPTIONS, auEncoding: "alaw" })).toBe(false);
    expect(needsAudioChoice("a.wav", "wav", "flac", DEFAULT_AUDIO_OPTIONS)).toBe(false);
    expect(needsAudioChoice("A.AIFC", "aiff", "aiff", DEFAULT_AUDIO_OPTIONS)).toBe(false);
    expect(needsAudioChoice("a.csv", "csv", "csv", DEFAULT_AUDIO_OPTIONS)).toBe(false);
  });

  it("refuse M4A as M4A, whatever is chosen, and let CAF be written again as CAF", () => {
    expect(needsAudioChoice("a.m4a", "m4a", "m4a", DEFAULT_AUDIO_OPTIONS)).toBe(true);
    expect(needsAudioChoice("a.m4a", "m4a", "m4a", { ...DEFAULT_AUDIO_OPTIONS, sampleRate: 22_050, channels: 1 })).toBe(true);
    expect(needsAudioChoice("a.caf", "caf", "caf", DEFAULT_AUDIO_OPTIONS)).toBe(false);
  });
});
