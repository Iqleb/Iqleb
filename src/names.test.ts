import { describe, expect, it } from "vitest";
import { displayName, isolatedName } from "./names";

describe("displayName", () => {
  it("escapes every bidirectional control", () => {
    const controls = [0x061c, 0x200e, 0x200f, 0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0x2066, 0x2067, 0x2068, 0x2069];
    for (const code of controls) {
      const hex = code.toString(16).toUpperCase().padStart(4, "0");
      expect(displayName(`a${String.fromCharCode(code)}b`)).toBe(`a<U+${hex}>b`);
    }
  });

  it("leaves right-to-left letters, ZWJ and ZWNJ alone", () => {
    for (const name of ["تقرير.csv", "דוח.csv", "👨\u200D👩.csv", "می\u200Cخواهم.csv"]) {
      expect(displayName(name)).toBe(name);
    }
  });
});

describe("isolatedName", () => {
  it("wraps the escaped name only for right-to-left text", () => {
    expect(isolatedName("(draft).csv", true)).toBe("\u2068(draft).csv\u2069");
    expect(isolatedName("a\u202Eb", true)).toBe("\u2068a<U+202E>b\u2069");
    expect(isolatedName("(draft).csv", false)).toBe("(draft).csv");
  });
});
