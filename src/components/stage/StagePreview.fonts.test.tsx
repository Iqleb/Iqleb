import { cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { inspection } from "../../testing/inspection";
import { collection, typeface } from "../../testing/stageFixtures";
import { captionItems, factPairs, gridColumns, gridRows, showPreview } from "../../testing/stagePreview";

afterEach(cleanup);

const otf = (over: Parameters<typeof typeface>[0] = {}) => inspection({ format: "otf", family: "font", font: typeface(over) });
const ttc = (over: Parameters<typeof collection>[0] = {}) => inspection({ format: "ttc", family: "font", font: collection(over) });

describe("font facts", () => {
  it("shows a single font as key-value rows under the singular caption", () => {
    showPreview(otf(), { name: "Amiri-Bold.otf" });
    expect(document.querySelector("table")).toBeNull();
    expect(factPairs()).toEqual([
      ["Family", "Amiri"],
      ["Style", "Bold"],
      ["Outlines", "CFF"],
      ["Glyphs", "1,320"],
    ]);
    expect(document.querySelector(".kvfacts")!.getAttribute("aria-label")).toBe("Facts about Amiri-Bold.otf");
    expect(captionItems()).toEqual(["Read from the font’s own tables"]);
  });

  it("adds Variable only for a variable font and leaves out what the font does not state", () => {
    showPreview(otf({ variable: true, outlines: "TrueType", family: undefined, glyphCount: undefined }));
    expect(factPairs()).toEqual([
      ["Style", "Bold"],
      ["Outlines", "TrueType"],
      ["Variable", "Yes"],
    ]);
  });

  it("shows a collection of four fonts as four rows under the plural caption", () => {
    showPreview(ttc());
    expect(document.querySelector("dl")).toBeNull();
    expect(gridColumns()).toEqual(["Font", "Style", "Outlines", "Glyphs"]);
    expect(gridRows()).toEqual([
      ["Noto Sans", "Regular", "TrueType", "3,200"],
      ["Noto Sans", "Bold", "TrueType", "3,200"],
      ["Noto Serif", "Regular", "CFF", "2,800"],
      ["Noto Serif", "Italic", "CFF", ""],
    ]);
    expect(captionItems()).toEqual(["Read from each font’s own tables"]);
  });

  it("says how many fonts are listed when the collection holds more", () => {
    showPreview(ttc({ members: 40 }));
    expect(captionItems()).toEqual(["First 4 of 40 fonts", "Read from each font’s own tables"]);
  });

  it("renders a font name with control characters as inert text", () => {
    showPreview(otf({ family: "Evil\u202Eeman", style: "<b>Bold</b>" }));
    expect(factPairs().slice(0, 2)).toEqual([
      ["Family", "Evil<U+202E>eman"],
      ["Style", "<b>Bold</b>"],
    ]);
    expect(document.querySelector("dd b")).toBeNull();
    expect([...document.querySelectorAll("dd > .factlist__text")].every((value) => value.getAttribute("dir") === "auto")).toBe(true);
  });
});
