import { describe, expect, it } from "vitest";
import { beforeConvert, whatChanged } from "./beforeConvert";
import { LANGS, makeTranslator } from "./i18n";
import type { ConvertOutcome, DesktopInspection, NoteDetail } from "./ipc.generated";
import { batchRowMessages } from "./messages";
import { dropRefusal } from "./onDrop";
import { DEFAULT_AUDIO_OPTIONS } from "./state";
import { colourWords, metaItems } from "./stageFacts";
import { inspection, picture } from "./testing/inspection";

const t = makeTranslator("en");
const png = (transparent?: boolean | null) =>
  inspection({ format: "png", family: "image", image: { ...picture!, colorType: "RGBA8", transparent } as DesktopInspection["image"] });
const flattened: NoteDetail = { kind: "transparencyFlattened", key: null, columns: [], count: null };
const written = (noteDetails: NoteDetail[]): ConvertOutcome => ({ rows: 0, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "/d/logo", noteDetails });
const before = (info: DesktopInspection, target = "jpg") => beforeConvert({ info, target, allFrames: false }, t);

describe("transparency of a picture before a JPG", () => {
  it("is not mentioned when no pixel is transparent", () => {
    expect(before(png(false))).toEqual([]);
  });

  it("is a certain loss when a pixel is transparent", () => {
    expect(before(png(true))).toEqual([
      expect.objectContaining({ title: "Transparency becomes white", body: "JPG can’t store transparent pixels.", tone: "loss" }),
    ]);
    expect(before(png(true), "webp")).toEqual([]);
  });

  it.each([null, undefined])("stays a possibility while the engine does not know (%s)", (transparent) => {
    expect(before(png(transparent))).toEqual([
      expect.objectContaining({ title: "Any transparent area becomes white", tone: "note" }),
    ]);
  });

  it("stops a dropped picture from converting by itself only when a pixel is transparent", () => {
    const routes = { png: { to: "jpg", updatedAt: 1, onDrop: true as const } };
    const refusal = (info: DesktopInspection) => dropRefusal({ path: "/d/logo.png", info, audio: DEFAULT_AUDIO_OPTIONS }, "jpg", routes, t);
    expect(refusal(png(true))).toBe("loss");
    expect(refusal(png(false))).toBeNull();
    expect(refusal(png(null))).toBeNull();
  });

  it("is not named in the facts line when no pixel is transparent", () => {
    expect(metaItems(png(false), t)).not.toContain("Has transparency");
    expect(metaItems(png(true), t)).toContain("Has transparency");
    expect(metaItems(png(null), t)).toContain("Has transparency");
    expect(colourWords("RGBA8", t)).toContain("Has transparency");
  });
});

describe("transparency of a picture after a conversion", () => {
  it("is said once, in the past, for a JPG", () => {
    const changed = whatChanged({ info: png(true), target: "jpg", allFrames: false }, written([flattened]), t);
    expect(changed).toEqual([expect.objectContaining({ title: "Transparency was written as white", tone: "loss" })]);
  });

  it("is said for a GIF whose partly transparent areas were flattened", () => {
    const gif = { info: png(true), target: "gif", allFrames: false };
    expect(beforeConvert(gif, t)).toEqual([]);
    expect(whatChanged(gif, written([flattened]), t)).toEqual([
      expect.objectContaining({ title: "Partial transparency was written over white", tone: "loss" }),
    ]);
    expect(whatChanged(gif, written([]), t)).toEqual([]);
  });

  it("names the format of the file on a row of its own", () => {
    const said = (output: string) => batchRowMessages([flattened], [], t, "logo.png", output)[0];
    expect(said("/d/logo.jpg")?.title).toBe("Transparency was written as white");
    expect(said("/d/logo.gif")?.title).toBe("Partial transparency was written over white");
    expect(said("/d/logo.gif")?.body).not.toContain("JPG");
  });

  it.each(["jpg", "gif"])("is said on a row as after a single file, in the past, for %s", (target) => {
    const single = whatChanged({ info: png(true), target, allFrames: false }, written([flattened]), t);
    expect(batchRowMessages([flattened], [], t, "logo.png", `/d/logo.${target}`)).toEqual(single);
  });

  it.each(LANGS.map((language) => language.code))("names GIF and not JPG in %s", (lang) => {
    const [message] = whatChanged({ info: png(true), target: "gif", allFrames: false }, written([flattened]), makeTranslator(lang));
    expect(message?.body).toContain("GIF");
    expect(message?.body).not.toContain("JPG");
  });
});
