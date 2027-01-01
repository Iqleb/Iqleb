import { describe, expect, it } from "vitest";
import { iconRefusals, withoutRefusedIcons } from "./formats";
import type { IconFit } from "./ipc.generated";

const fit = (width: number, ico: boolean, icns: boolean): IconFit => ({ width, height: width, ico, icns });
const TARGETS = ["png", "ico", "icns", "pdf"];

describe("iconRefusals", () => {
  it("refuses both icon targets for a 300 px picture and neither for a 256 px one", () => {
    const small = iconRefusals(TARGETS, ["a.png"], new Map([["a.png", fit(256, true, true)]]));
    const big = iconRefusals(TARGETS, ["a.png"], new Map([["a.png", fit(300, false, false)]]));

    expect(small).toEqual([]);
    expect(withoutRefusedIcons(TARGETS, big)).toEqual(["png", "pdf"]);
    expect(big.map((refusal) => refusal.target)).toEqual(["ico", "icns"]);
  });

  it("refuses only the format a picture does not fit", () => {
    const refusals = iconRefusals(TARGETS, ["a.png"], new Map([["a.png", fit(512, false, true)]]));

    expect(withoutRefusedIcons(TARGETS, refusals)).toEqual(["png", "icns", "pdf"]);
  });

  it("offers a target only when every picture of a selection fits, naming the first that does not", () => {
    const fits = new Map([
      ["a.png", fit(64, true, true)],
      ["b.png", fit(48, true, false)],
      ["c.png", fit(300, false, false)],
    ]);

    const refusals = iconRefusals(TARGETS, ["a.png", "b.png", "c.png"], fits);

    expect(refusals.map(({ target, path }) => [target, path])).toEqual([
      ["ico", "c.png"],
      ["icns", "b.png"],
    ]);
  });

  it("keeps a target whose size is unknown and ignores targets that are not offered", () => {
    expect(iconRefusals(TARGETS, ["a.png"], new Map([["a.png", null]]))).toEqual([]);
    expect(iconRefusals(TARGETS, ["a.png"], new Map())).toEqual([]);
    expect(iconRefusals(["png"], ["a.png"], new Map([["a.png", fit(300, false, false)]]))).toEqual([]);
  });
});
