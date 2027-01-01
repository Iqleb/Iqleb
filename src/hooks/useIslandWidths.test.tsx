import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { shownIslands, storedIslandWidth, useIslandWidths, widestIsland } from "./useIslandWidths";

const both = { list: true, panel: true };
const stage = (frame: number, list: number | null, panel: number | null) =>
  frame - 16 - (list === null ? 0 : list + 8) - (panel === null ? 0 : panel + 8);

function resize(width: number) {
  window.innerWidth = width;
  act(() => void window.dispatchEvent(new Event("resize")));
}

afterEach(() => {
  cleanup();
  window.innerWidth = 1024;
});

describe("a stored island width", () => {
  it.each([
    ["list", 300, 300],
    ["list", 160, 160],
    ["list", 440, 440],
    ["list", 20, 240],
    ["list", 9999, 240],
    ["list", "x", 240],
    ["list", undefined, 240],
    ["list", null, 240],
    ["list", Number.NaN, 240],
    ["panel", 420, 420],
    ["panel", 279, 380],
    ["panel", 601, 380],
    ["panel", "380", 380],
  ] as const)("reads the %s width %j as %i", (side, raw, width) => {
    expect(storedIslandWidth(side, raw)).toBe(width);
  });
});

describe("the widest an island may be", () => {
  it("leaves the stage 480px beside a 380px panel", () => {
    expect(widestIsland("list", 1280, 380)).toBe(388);
    expect(stage(1280, 388, 380)).toBe(480);
  });

  it("is the list's minimum in a 1024px frame beside a 380px panel", () => {
    expect(widestIsland("list", 1024, 380)).toBe(160);
  });

  it("is the island's own limit when the window has room", () => {
    expect(widestIsland("list", 1920, 380)).toBe(440);
    expect(widestIsland("panel", 1920, 440)).toBe(600);
  });

  it("leaves the stage 480px beside one island", () => {
    expect(widestIsland("panel", 1024, null)).toBe(520);
    expect(stage(1024, null, 520)).toBe(480);
    expect(widestIsland("list", 900, null)).toBe(396);
  });
});

describe("the islands as drawn", () => {
  it("draws the saved widths when the window has room", () => {
    expect(shownIslands({ list: 300, panel: 420 }, both, 1920)).toEqual({
      list: { width: 300, max: 440 },
      panel: { width: 420, max: 600 },
    });
  });

  it("narrows the list first and never leaves the stage under 480px", () => {
    const shown = shownIslands({ list: 440, panel: 380 }, both, 1280);
    expect(shown.list).toEqual({ width: 388, max: 388 });
    expect(shown.panel).toEqual({ width: 380, max: 380 });
    expect(stage(1280, shown.list!.width, shown.panel!.width)).toBe(480);
  });

  it("keeps the widest panel whole beside the list at 1280px", () => {
    const shown = shownIslands({ list: 440, panel: 600 }, both, 1280);
    expect(shown.list).toEqual({ width: 168, max: 168 });
    expect(shown.panel).toEqual({ width: 600, max: 600 });
    expect(stage(1280, 168, 600)).toBe(480);
  });

  it("draws no list beside an open panel under 1280px", () => {
    expect(shownIslands({ list: 240, panel: 380 }, both, 1279)).toEqual({ list: null, panel: { width: 380, max: 600 } });
    expect(shownIslands({ list: 240, panel: 380 }, both, 1024)).toEqual({ list: null, panel: { width: 380, max: 520 } });
  });

  it("draws only the islands that are open", () => {
    expect(shownIslands({ list: 240, panel: 380 }, { list: true, panel: false }, 1024)).toEqual({
      list: { width: 240, max: 440 },
      panel: null,
    });
    expect(shownIslands({ list: 240, panel: 380 }, { list: false, panel: false }, 1024)).toEqual({ list: null, panel: null });
  });

  it.each([899, 880, 560, 320])("leaves both islands to the stylesheet in a %ipx frame", (frame) => {
    expect(shownIslands({ list: 300, panel: 420 }, both, frame)).toEqual({ list: null, panel: null });
  });

  it("draws the handles from 900px", () => {
    expect(shownIslands({ list: 300, panel: 420 }, { list: false, panel: true }, 900)).toEqual({
      list: null,
      panel: { width: 396, max: 396 },
    });
  });
});

describe("useIslandWidths", () => {
  it("clamps the drawn width again when the window changes size, and keeps what was saved", () => {
    const saved = { list: 240, panel: 600 };
    window.innerWidth = 1920;
    const { result } = renderHook(() => useIslandWidths(saved, { list: false, panel: true }));
    expect(result.current.panel).toEqual({ width: 600, max: 600 });
    resize(1000);
    expect(result.current.panel).toEqual({ width: 496, max: 496 });
    resize(880);
    expect(result.current.panel).toBeNull();
    resize(1920);
    expect(result.current.panel).toEqual({ width: 600, max: 600 });
    expect(saved).toEqual({ list: 240, panel: 600 });
  });
});
