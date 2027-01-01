import { cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { inspection } from "../../testing/inspection";
import { captions } from "../../testing/stageFixtures";
import { cueClock } from "./CueList";
import { captionItems, gridColumns, gridRows, showPreview } from "../../testing/stagePreview";

afterEach(cleanup);

const srt = (over: Parameters<typeof captions>[0] = {}) => inspection({ format: "srt", family: "subtitle", subtitle: captions(over) });

describe("caption cue list", () => {
  it("lists exactly the first cues the inspection holds", () => {
    showPreview(srt());
    expect(gridColumns()).toEqual(["Start", "End", "Text"]);
    expect(gridRows()).toEqual([
      ["0:00:04.000", "0:00:06.500", "Good evening."],
      ["0:00:07.120", "0:00:09.045", "مساء الخير"],
      ["1:02:03.004", "1:02:05.000", "<b>The end</b>"],
    ]);
  });

  it("draws an italic cue italic and renders markup in a cue as text", () => {
    showPreview(srt());
    const texts = [...document.querySelectorAll("tbody td:last-child")];
    expect(texts.map((cell) => cell.querySelector("i") !== null)).toEqual([false, true, false]);
    expect(texts[2].querySelector("b")).toBeNull();
    expect(texts.every((cell) => cell.firstElementChild!.getAttribute("dir") === "auto")).toBe(true);
  });

  it("isolates the clock times as left-to-right", () => {
    showPreview(srt(), { lang: "ar" });
    const first = document.querySelector("tbody tr")!;
    expect([...first.querySelectorAll("span[dir=ltr]")].map((span) => span.textContent)).toEqual(["0:00:04.000", "0:00:06.500"]);
  });

  it("says First when the file has more cues and All when the list is complete", () => {
    showPreview(srt());
    expect(captionItems()).toEqual(["First 3 cues, read as Windows-1256"]);
    cleanup();
    showPreview(srt({ cues: 3 }));
    expect(captionItems()).toEqual(["All 3 cues, read as Windows-1256"]);
  });

  it.each([
    ["utf-8", "UTF-8"],
    ["koi8-r", "koi8-r"],
  ])("names the encoding %s, which the inspection read the file as, by the name it has in the settings: %s", (encoding, name) => {
    showPreview(srt({ encoding }));
    expect(captionItems()).toEqual([`First 3 cues, read as ${name}`]);
  });

  it("shows nothing when the inspection holds no cue list", () => {
    const { container } = showPreview(srt({ firstCues: undefined }));
    expect(container.innerHTML).toBe("");
  });

  it("writes a cue time with hours and milliseconds", () => {
    expect(cueClock(0)).toBe("0:00:00.000");
    expect(cueClock(3_723_004)).toBe("1:02:03.004");
  });
});
