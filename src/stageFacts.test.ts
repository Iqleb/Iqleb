import { describe, expect, it } from "vitest";
import { AUDIO_TARGET_KEEPS, MODEL_TARGET_KEEPS } from "./formats.generated";
import { LANGS, makeTranslator } from "./i18n";
import {
  contentFacts,
  keepsEverySample,
  metaItems,
  modelKeeps,
  slideRatio,
  spanClock,
  tagsLeftOut,
} from "./stageFacts";
import { COVER_FIELD } from "./tagNames";
import { DEFAULT_AUDIO_OPTIONS } from "./state";
import { inspection } from "./testing/inspection";
import { FAMILY_FIXTURES, captions, collection, deck, mesh, movie, sound, typeface, zip } from "./testing/stageFixtures";

const t = makeTranslator("en");

describe("stage facts line", () => {
  it("reads a MOV as length, one video stream and two audio streams", () => {
    expect(contentFacts(FAMILY_FIXTURES.video, t)).toEqual(["38:31", "1 video stream", "2 audio streams"]);
  });

  it("orders every family as format, main count or length, size, then the rest", () => {
    expect(metaItems(FAMILY_FIXTURES.video, t)).toEqual(["MOV", "38:31", "2.0 KB", "1 video stream", "2 audio streams"]);
    expect(metaItems(FAMILY_FIXTURES.presentation, t)).toEqual(["PPTX", "24 slides", "2.0 KB", "16:9"]);
    expect(metaItems(FAMILY_FIXTURES.audio, t)).toEqual(["WAV", "1:05", "2.0 KB", "PCM 24-bit", "48 kHz", "Stereo"]);
    expect(metaItems(FAMILY_FIXTURES.subtitle, t)).toEqual(["SRT", "486 cues", "2.0 KB", "0:00:04 to 0:38:31"]);
    expect(metaItems(FAMILY_FIXTURES.archive, t)).toEqual(["ZIP", "1,991 files in 46 folders", "2.0 KB"]);
    expect(metaItems(FAMILY_FIXTURES.font, t)).toEqual(["OTF", "1,320 glyphs", "2.0 KB", "Amiri", "Bold"]);
    expect(metaItems(FAMILY_FIXTURES.model, t)).toEqual(["OBJ", "212,440 triangles", "2.0 KB"]);
    expect(metaItems(FAMILY_FIXTURES.tabular, t)).toEqual(["CSV", "2 rows", "2.0 KB", "1 column"]);
  });

  it("never states a column count for a family that is not a table", () => {
    for (const { code } of LANGS) {
      const local = makeTranslator(code);
      const counts = [0, 1, 2, 3, 11, 100].map((count) => local("columnCount", { count }));
      for (const [family, info] of Object.entries(FAMILY_FIXTURES)) {
        if (family === "tabular") continue;
        for (const fact of metaItems(info, local)) expect(counts, `${code} ${family}`).not.toContain(fact);
      }
    }
    const bare = inspection({ format: "mov", family: "video" });
    expect(metaItems(bare, t)).toEqual(["MOV"]);
  });

  it("leaves out a fact the inspection does not hold", () => {
    const video = inspection({ format: "mov", family: "video", video: movie({ durationSeconds: null, streams: [] }) });
    expect(metaItems(video, t)).toEqual(["MOV"]);
    const subtitle = inspection({ format: "srt", family: "subtitle", subtitle: captions({ firstMs: null, lastMs: null }) });
    expect(metaItems(subtitle, t)).toEqual(["SRT", "486 cues"]);
    const audio = inspection({ format: "flac", family: "audio", audio: sound({ durationSeconds: null, bitDepth: null, channels: 1 }) });
    expect(metaItems(audio, t)).toEqual(["FLAC", "PCM", "48 kHz", "Mono"]);
    const font = inspection({ format: "ttf", family: "font", font: typeface({ glyphCount: undefined, family: undefined, style: undefined }) });
    expect(metaItems(font, t)).toEqual(["TTF"]);
  });

  it("names more than two channels by their count and a fractional rate in kilohertz", () => {
    const audio = inspection({ format: "wav", family: "audio", audio: sound({ channels: 6, sampleRate: 44_100, durationSeconds: null }) });
    expect(contentFacts(audio, t)).toEqual(["PCM 24-bit", "44.1 kHz", "6 channels"]);
  });

  it("states files alone for an archive without folders, and Encrypted when it is", () => {
    const flat = inspection({ format: "zip", family: "archive", archive: zip({ files: 1, directories: 0, encrypted: true }) });
    expect(contentFacts(flat, t)).toEqual(["1 file", "Encrypted"]);
  });

  it("leads a collection with its font count", () => {
    const fonts = inspection({ format: "ttc", family: "font", font: collection() });
    expect(contentFacts(fonts, t)).toEqual(["4 fonts"]);
  });

  it("leads a file holding one font with its glyph count, not a font count", () => {
    const one = inspection({ format: "ttc", family: "font", font: collection({ members: 1, glyphCount: 120, memberFonts: [] }) });
    expect(contentFacts(one, t)[0]).toBe("120 glyphs");
  });

  it("names one folder of an archive", () => {
    const one = inspection({ format: "zip", family: "archive", archive: zip({ files: 3, directories: 1 }) });
    expect(contentFacts(one, t)[0]).toBe("3 files in 1 folder");
  });

  it("keeps three decimals of a sample rate in kilohertz", () => {
    const audio = inspection({ format: "wav", family: "audio", audio: sound({ sampleRate: 11_025, durationSeconds: null }) });
    expect(contentFacts(audio, t)).toContain("11.025 kHz");
  });

  it("writes the caption span as hours, minutes and seconds", () => {
    expect(spanClock(4_000)).toBe("0:00:04");
    expect(spanClock(2_311_999)).toBe("0:38:31");
    expect(spanClock(36_000_000)).toBe("10:00:00");
  });
});

describe("slide ratio", () => {
  it.each([
    [12_192_000, 6_858_000, "16:9"],
    [9_144_000, 6_858_000, "4:3"],
    [9_144_000, 5_715_000, "16:10"],
  ])("names %i by %i as %s", (slideWidthEmu, slideHeightEmu, ratio) => {
    expect(slideRatio(deck({ slideWidthEmu, slideHeightEmu }))).toBe(ratio);
  });

  it("names no ratio that the size does not reduce to exactly, or that is missing", () => {
    expect(slideRatio(deck({ slideWidthEmu: 12_192_001, slideHeightEmu: 6_858_000 }))).toBeNull();
    expect(slideRatio(deck({ slideWidthEmu: null, slideHeightEmu: null }))).toBeNull();
    expect(slideRatio(deck({ slideWidthEmu: 6_858_000, slideHeightEmu: 12_192_000 }))).toBeNull();
  });
});

describe("every-sample claim", () => {
  const targets = Object.entries(AUDIO_TARGET_KEEPS);

  it("holds for every target at its largest bit depth and fails one bit above it", () => {
    expect(targets.length).toBeGreaterThan(0);
    for (const [target, keeps] of targets) {
      expect(keepsEverySample(sound({ codec: "FLAC", bitDepth: keeps.maxBitDepth }), target, DEFAULT_AUDIO_OPTIONS), target).toBe(true);
      expect(keepsEverySample(sound({ codec: "FLAC", bitDepth: keeps.maxBitDepth + 1 }), target, DEFAULT_AUDIO_OPTIONS), target).toBe(false);
    }
  });

  it.each([
    ["flac", false],
    ["m4a", false],
    ["wav", true],
    ["aiff", true],
    ["caf", true],
    ["au", true],
  ])("is made for 32-bit PCM, which can be float, to %s: %s", (target, kept) => {
    expect(keepsEverySample(sound({ codec: "PCM", bitDepth: 32 }), target, DEFAULT_AUDIO_OPTIONS)).toBe(kept);
    expect(keepsEverySample(sound({ codec: "PCM", bitDepth: 24 }), target, DEFAULT_AUDIO_OPTIONS)).toBe(true);
  });

  it("fails for a 24-bit WAV going to a 16-bit companded target", () => {
    const companded = targets.filter(([, keeps]) => keeps.compandedMaxBitDepth !== undefined);
    expect(companded.length).toBeGreaterThan(0);
    for (const [target, keeps] of companded) {
      expect(keeps.compandedMaxBitDepth).toBeLessThan(24);
      for (const auEncoding of ["mulaw", "alaw"] as const) {
        expect(keepsEverySample(sound({ bitDepth: 24 }), target, { ...DEFAULT_AUDIO_OPTIONS, auEncoding })).toBe(false);
      }
      expect(keepsEverySample(sound({ bitDepth: 24 }), target, { ...DEFAULT_AUDIO_OPTIONS, auEncoding: "pcm" })).toBe(true);
    }
  });

  it("fails when a sample rate, a channel count or a quality is set by hand", () => {
    const audio = sound({ bitDepth: 16 });
    expect(keepsEverySample(audio, "flac", { ...DEFAULT_AUDIO_OPTIONS, sampleRate: 44_100 })).toBe(false);
    expect(keepsEverySample(audio, "flac", { ...DEFAULT_AUDIO_OPTIONS, channels: 1 })).toBe(false);
    expect(keepsEverySample(audio, "m4a", { ...DEFAULT_AUDIO_OPTIONS, quality: "high" })).toBe(false);
    expect(keepsEverySample(audio, "flac", { ...DEFAULT_AUDIO_OPTIONS, flacLevel: 8 })).toBe(true);
  });

  it("fails for a lossy source, an unknown bit depth and a target outside the table", () => {
    expect(keepsEverySample(sound({ lossy: true }), "wav", DEFAULT_AUDIO_OPTIONS)).toBe(false);
    expect(keepsEverySample(sound({ bitDepth: null }), "wav", DEFAULT_AUDIO_OPTIONS)).toBe(false);
    expect(keepsEverySample(sound(), "toString", DEFAULT_AUDIO_OPTIONS)).toBe(false);
  });
});

describe("tags a target leaves out", () => {
  const fields = ["title", "artist", "album", "album artist", "track", "disc", "year", "genre", "comment"];
  const tagged = sound({ tags: fields.map((field) => ({ field, value: field })), coverBytes: 1024 });

  it("lists exactly the fields missing from the target's tag list", () => {
    for (const [target, keeps] of Object.entries(AUDIO_TARGET_KEEPS)) {
      expect(tagsLeftOut(tagged, target), target).toEqual([...fields, COVER_FIELD].filter((field) => !keeps.tags.includes(field)));
    }
    expect(Object.keys(AUDIO_TARGET_KEEPS).some((target) => tagsLeftOut(tagged, target)!.length > 0)).toBe(true);
    expect(Object.keys(AUDIO_TARGET_KEEPS).some((target) => tagsLeftOut(tagged, target)!.length === 0)).toBe(true);
  });

  it("lists nothing for a file without tags and knows nothing about an unlisted target", () => {
    expect(tagsLeftOut(sound(), "aiff")).toEqual([]);
    expect(tagsLeftOut(tagged, "mp3")).toBeNull();
  });
});

describe("what a model target keeps", () => {
  const full = mesh({ hasNormals: true, hasTextureCoordinates: true, hasVertexColours: true, groups: 2, materials: 1 });
  const KEYS = {
    normals: "modelNormals",
    textureCoordinates: "modelTextureCoordinates",
    vertexColours: "modelVertexColours",
    groups: "modelGroups",
    materials: "modelMaterials",
  } as const;

  it("splits what the file has by the target's row of the table", () => {
    for (const [target, keeps] of Object.entries(MODEL_TARGET_KEEPS)) {
      const features = Object.keys(KEYS) as (keyof typeof KEYS)[];
      expect(modelKeeps(full, target), target).toEqual({
        kept: features.filter((feature) => keeps[feature]).map((feature) => KEYS[feature]),
        leftOut: features.filter((feature) => !keeps[feature]).map((feature) => KEYS[feature]),
      });
    }
  });

  it("lists no feature the file does not have", () => {
    const bare = mesh({ hasNormals: false, groups: 0, materials: 0 });
    for (const target of Object.keys(MODEL_TARGET_KEEPS)) expect(modelKeeps(bare, target)).toEqual({ kept: [], leftOut: [] });
  });

  it("names materials only when a face uses one, not for a library that is only named", () => {
    const library = mesh({ hasNormals: false, groups: 0, materials: 0, materialLibrary: "scene.mtl" });
    for (const target of Object.keys(MODEL_TARGET_KEEPS)) expect(modelKeeps(library, target)).toEqual({ kept: [], leftOut: [] });
  });

  it("knows nothing about a target outside the table", () => {
    expect(modelKeeps(full, "glb")).toBeNull();
  });
});
