import { afterEach, describe, expect, it } from "vitest";
import { showInFolderLabel, showInFolderTitle, shownName } from "./shownName";
import { makeTranslator } from "./i18n";
import { detectPlatform, setPlatform } from "./platform";

const t = makeTranslator("en");

describe("shownName", () => {
  it("keeps the base name of a path by default", () => {
    expect(shownName("/data/a/b.csv", t)).toBe("b.csv");
    expect(shownName("C:\\data\\b.csv", t)).toBe("b.csv");
    expect(shownName("/data/a\\b.csv", t)).toBe("a\\b.csv");
  });

  it("keeps a name whole and escapes bidi controls", () => {
    expect(shownName("archive/2024", t, false)).toBe("archive/2024");
    expect(shownName("C:\\data\\t", t, false)).toBe("C:\\data\\t");
    expect(shownName("a\u202Eb", t, false)).toBe("a<U+202E>b");
  });
});

describe("the control that shows a file where it lies", () => {
  afterEach(() => setPlatform(detectPlatform(navigator.userAgent)));

  it.each([
    ["windows", "Show in folder", "Opens /d/out with a.csv selected"],
    ["linux", "Show in folder", "Opens /d/out in your file manager"],
    ["macos", "Show in Finder", "Opens /d/out in Finder with a.csv selected"],
  ] as const)("is worded for %s", (platform, label, title) => {
    setPlatform(platform);
    expect(showInFolderLabel(t)).toBe(label);
    expect(showInFolderTitle("/d/out/a.csv", t)).toBe(title);
  });
});
