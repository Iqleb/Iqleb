import { describe, expect, it } from "vitest";
import { beforeConvert, whatChanged } from "./beforeConvert";
import { targetsFor } from "./formats";
import { LANGS, makeTranslator } from "./i18n";
import type { ConvertOutcome, DesktopInspection } from "./ipc.generated";
import { slidesNeedOption } from "./messages";
import { inspection, picture } from "./testing/inspection";

const t = makeTranslator("en");
const outcome = { rows: 0, inputBytes: 1, outputBytes: 1, outputPath: "/d/a.jpg", notes: [], noteDetails: [], diagnostics: [] } as unknown as ConvertOutcome;
const png = (colorType: string) => inspection({ format: "png", family: "image", image: { ...picture!, colorType } });
const deck = (slides: number) =>
  inspection({ format: "pptx", family: "presentation", presentation: { slides } as DesktopInspection["presentation"] });
const input = (info: DesktopInspection) => ({ info, target: "jpg", allFrames: false });

describe("the JPG target the app offers", () => {
  it("is the token jpg", () => {
    for (const format of ["png", "pptx"]) {
      expect(targetsFor(format)).toContain("jpg");
      expect(targetsFor(format)).not.toContain("jpeg");
    }
  });

  it("says before that any transparent area becomes white, as a note, only for a picture with an alpha channel", () => {
    expect(beforeConvert(input(png("RGBA8")), t)).toEqual([
      expect.objectContaining({ title: "Any transparent area becomes white", tone: "note" }),
    ]);
    expect(beforeConvert(input(png("RGB8")), t)).toEqual([]);
  });

  it("says after that transparency became white only when the engine flattened some", () => {
    const written = (kinds: string[], target = "jpg") =>
      whatChanged({ ...input(png("RGBA8")), target }, { ...outcome, noteDetails: kinds.map((kind) => ({ kind, columns: [] })) } as unknown as ConvertOutcome, t);
    expect(written(["transparencyFlattened"])).toEqual([
      expect.objectContaining({ title: "Transparency was written as white", body: "JPG can’t store transparent pixels.", tone: "loss" }),
    ]);
    expect(written([])).toEqual([]);
    expect(written(["transparencyFlattened"], "webp")).toEqual([]);
  });

  it.each(LANGS.map(({ code }) => code))("names the format JPG in the %s notice", (code) => {
    const body = makeTranslator(code)("noticeTransparencyBody");
    expect(body).toContain("JPG");
    expect(body).not.toContain("JPEG");
  });

  it("offers every slide of a deck of several slides", () => {
    expect(slidesNeedOption(deck(3), "jpg")).toBe(true);
    expect(slidesNeedOption(deck(1), "jpg")).toBe(false);
  });
});
