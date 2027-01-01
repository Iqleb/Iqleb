import { describe, expect, it } from "vitest";
import { clampPdfMargin } from "../../../formats";

describe("clampPdfMargin", () => {
  it("clamps the margin into the engine's range", () => {
    expect(clampPdfMargin("12.4")).toBe(12);
    expect(clampPdfMargin(-3)).toBe(0);
    expect(clampPdfMargin(999)).toBe(50);
    expect(clampPdfMargin("x")).toBe(0);
  });
});
