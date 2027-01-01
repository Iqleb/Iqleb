import { describe, expect, it } from "vitest";
import { errorBody, LANGS, makeTranslator, type Lang } from "./i18n";

const sources = Object.values(
  import.meta.glob<string>(["../core/src/video/error.rs", "../core/src/font/*.rs", "../core/src/model/*.rs"], { query: "?raw", import: "default", eager: true }),
);
const codes = (pattern: RegExp) => [...new Set(sources.flatMap((source) => [...source.matchAll(pattern)].map((match) => match[1])))];

const TRAVELS_AS_FIDELITY_LOSS = "video-fidelity-loss";
const REFUSALS: Record<string, string[]> = {
  "video-refused": codes(/=> "(video-[a-z-]+)"/g).filter((code) => code !== TRAVELS_AS_FIDELITY_LOSS),
  "font-refused": codes(/refused\(\s*"(font-[a-z-]+)"/g),
  "model-refused": codes(/refused\(\s*"(model-[a-z-]+)"/g),
};
const every = Object.entries(REFUSALS).flatMap(([kind, refusals]) => refusals.map((refusal) => ({ kind, refusal })));

const RAW = "RAW ENGLISH SENTENCE";
const said = (lang: Lang, kind: string, refusal: string) =>
  errorBody(makeTranslator(lang), { kind, message: RAW, fields: { refusal, message: RAW } });

describe("a refused video, font or 3D model", () => {
  it("reads the engine's list of refusals", () => {
    expect(Object.values(REFUSALS).every((refusals) => refusals.length > 8)).toBe(true);
  });

  describe.each(LANGS.map(({ code }) => code))("in %s", (lang) => {
    it.each(every)("$refusal says what happened and what to do next, not the engine's sentence", ({ kind, refusal }) => {
      const text = said(lang, kind, refusal);
      expect(text).not.toContain(RAW);
      expect(text).not.toMatch(/[{}]/);
      expect(text.split(/\. |。/).filter(Boolean).length).toBeGreaterThan(1);
      if (lang !== "en") expect(text).not.toBe(said("en", kind, refusal));
    });
  });

  it.each([
    ["video-refused", "video-codec-not-carried", "Choose another format."],
    ["video-refused", "video-audio-codec-unavailable", "Choose a video format instead"],
    ["video-refused", "video-audio-reencode-unavailable", "Clear those audio settings"],
    ["video-refused", "video-no-video-stream", "Choose an audio format instead."],
    ["video-refused", "video-no-audio-stream", "Choose a video format instead."],
    ["video-refused", "video-duration-limit", "then convert each part."],
    ["video-refused", "video-resolution-limit", "Save a simpler copy from a video editor"],
    ["video-refused", "video-disk-space", "Free some space or choose another folder"],
    ["video-refused", "video-needs-memory", "Close other apps"],
    ["video-refused", "video-protected", "Open a copy that isn’t protected."],
    ["font-refused", "font-outline-mismatch", "Choose another font format."],
    ["font-refused", "font-eot-compressed", "Open the TTF or OTF file of the same font instead."],
    ["font-refused", "font-collection", "Rename it so that it ends in .ttc"],
    ["model-refused", "model-face-count", "Save a simpler copy from a 3D app"],
    ["model-refused", "model-stl-multiple-solids", "Save each solid as its own file"],
    ["model-refused", "model-ply-count", "Save a new copy from the app that made it"],
  ])("words %s %s with its own next step", (kind, refusal, step) => {
    expect(said("en", kind, refusal)).toContain(step);
  });

  it("does not advise choosing another format when no audio format can decode the stream", () => {
    expect(said("en", "video-refused", "video-audio-codec-unavailable")).not.toContain("Choose another format.");
  });

  it("keeps the ending of a font collection readable in Arabic", () => {
    expect(said("ar", "font-refused", "font-collection")).toContain("\u2066.ttc\u2069");
  });
});
