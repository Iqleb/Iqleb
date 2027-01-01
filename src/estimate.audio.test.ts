import { describe, expect, it } from "vitest";
import { estimateSeconds } from "./estimate";

describe("estimateSeconds for audio", () => {
  it("divides the recording's duration by the measured speed of the target", () => {
    expect(estimateSeconds("a.wav", "wav", "flac", 100, 800)).toBe(10);
    expect(estimateSeconds("a.flac", "flac", "wav", 100, 3000)).toBe(10);
    expect(estimateSeconds("a.wav", "wav", "aiff", null, 3000)).toBe(10);
  });

  it("gives no estimate when the duration is unknown", () => {
    expect(estimateSeconds("a.wav", "wav", "flac", 100, null)).toBeNull();
    expect(estimateSeconds("a.wav", "wav", "flac", 100)).toBeNull();
  });
});
