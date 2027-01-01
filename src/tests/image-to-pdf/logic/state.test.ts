import { describe, expect, it } from "vitest";
import { pdfArgs } from "../../../state";

describe("pdfArgs", () => {
  it("carries the page options and the frames choice to the backend shape", () => {
    expect(pdfArgs({ pageSize: "a4", marginMm: 12, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const })).toEqual({
      pageSize: "a4",
      marginMm: 12,
      orientation: "auto",
      repeatHeader: true,
      allFrames: false,
      allSheets: false,
    });
    expect(pdfArgs({ pageSize: "letter", marginMm: 0, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const }, true)).toEqual({
      pageSize: "letter",
      marginMm: 0,
      orientation: "auto",
      repeatHeader: true,
      allFrames: true,
      allSheets: false,
    });
  });
});
