import { describe, expect, it } from "vitest";
import { imageFor, isSvgPath, type ImageOptions } from "./state";

const base: ImageOptions = { quality: 90, lossless: false, stripMetadata: true };

describe("imageFor", () => {
  it("recognises SVG paths by extension, in any case", () => {
    expect(["a.svg", "dir/A.SVG", "C:\\x\\b.Svg"].every(isSvgPath)).toBe(true);
    expect(["a.svgz", "svg", "a.png", "a.svg.png"].some(isSvgPath)).toBe(false);
  });

  it("keeps the size when every input is an SVG", () => {
    const image = { ...base, svgSize: "2x" };
    expect(imageFor(image, ["a.svg", "b.SVG"])).toBe(image);
  });

  it("drops the size as soon as one input is not an SVG, so a mixed batch is not refused", () => {
    expect(imageFor({ ...base, svgSize: "2x" }, ["a.svg", "b.png"])).toEqual({ ...base, svgSize: undefined });
  });

  it("leaves options without a size untouched", () => {
    expect(imageFor(base, ["b.png"])).toBe(base);
    expect(imageFor({ ...base, svgSize: "" }, ["b.png"]).svgSize).toBe("");
  });
});
