import { describe, expect, it } from "vitest";
import { errorBody, errorTitle, LANGS, makeTranslator } from "./i18n";

const REFUSALS: Record<string, Record<string, string>> = {
  "audio-sample-rate": { path: "a.wav", rate: "400000", min: "1", max: "384000" },
  "audio-duration-limit": { path: "a.wav", duration: "5 h 0 min", limit: "4 h 0 min" },
  "audio-sample-limit": { path: "a.wav", samples: "9000000000", limit: "8000000000" },
  "audio-channel-limit": { path: "a.wav", channels: "33", limit: "32" },
  "audio-tag-limit": { path: "a.flac", size: "2.0 MiB", limit: "1.0 MiB" },
  "audio-art-limit": { path: "a.flac", size: "64.0 MiB", limit: "32.0 MiB" },
  "audio-output-limit": { path: "a.wav", size: "5.0 GiB", limit: "4.0 GiB" },
  "audio-needs-memory": { path: "a.wav", size: "3.0 GiB", limit: "1.0 GiB" },
  "audio-quality-unsupported": { output: "o.wav", codec: "WAV", setting: "compression level" },
  "audio-bitrate-range": { output: "o.mp3", kbps: "9000", min: "8", max: "320" },
  "audio-target-sample-rate": { output: "o.mp3", codec: "MP3", rate: "96000", held: "8000 to 48000 Hz" },
  "audio-target-channels": { output: "o.mp3", codec: "MP3", from: "6", to: "2" },
};

const RAW = "RAW ENGLISH SENTENCE";

function body(lang: (typeof LANGS)[number]["code"], refusal: string, over: Record<string, string> = {}) {
  return errorBody(makeTranslator(lang), {
    kind: "audio-refused",
    message: RAW,
    fields: { refusal, message: RAW, ...REFUSALS[refusal], ...over },
  });
}

describe.each(LANGS.map((language) => language.code))("audio refusals in %s", (lang) => {
  it.each(Object.keys(REFUSALS))("words %s without the raw sentence or a stray placeholder", (refusal) => {
    const text = body(lang, refusal);
    expect(text).not.toContain(RAW);
    expect(text).not.toMatch(/[{}]/);
  });

  it("titles audio-refused and fidelity-loss apart from the generic fallback", () => {
    const t = makeTranslator(lang);
    expect(errorTitle(t, "audio-refused")).not.toBe(t("errorInternal"));
    expect(errorTitle(t, "fidelity-loss")).not.toBe(t("errorInternal"));
    expect(errorTitle(t, "audio-refused")).not.toBe(errorTitle(t, "fidelity-loss"));
  });

  it("words fidelity-loss from its output and kinds", () => {
    const text = errorBody(makeTranslator(lang), {
      kind: "fidelity-loss",
      message: RAW,
      fields: { output: "o.mp3", kinds: "audioLossyEncode" },
    });
    expect(text).toContain("o.mp3");
    expect(text).toContain("audioLossyEncode");
    expect(text).not.toContain(RAW);
  });

  it("falls back to the engine sentence for a refusal it has no wording for", () => {
    expect(body(lang, "audio-unheard-of")).toBe(RAW);
  });
});

describe("audio refusal numbers and names", () => {
  it("groups counts with the separators of the language", () => {
    expect(body("en", "audio-sample-rate")).toContain("400,000 Hz");
    expect(body("fr", "audio-sample-limit").replace(/\s/g, " ")).toContain("9 000 000 000");
  });

  it("keeps the English sentence of the CLI in English", () => {
    expect(body("en", "audio-channel-limit")).toBe("'a.wav' has 33 channels, above the 32 Iqleb converts.");
  });

  it("isolates file names and sizes in Arabic", () => {
    expect(body("ar", "audio-tag-limit")).toContain("\u2066a.flac\u2069");
    expect(body("ar", "audio-tag-limit")).toContain("\u20662.0 MiB\u2069");
    expect(body("ar", "audio-bitrate-range")).toContain("\u2066o.mp3\u2069");
  });

  it("shows bidirectional controls in a name as visible text", () => {
    expect(body("en", "audio-channel-limit", { path: "a‮b.wav" })).toContain("<U+202E>");
    expect(body("en", "audio-quality-unsupported", { output: "a‮b.wav" })).toContain("<U+202E>");
  });
});
