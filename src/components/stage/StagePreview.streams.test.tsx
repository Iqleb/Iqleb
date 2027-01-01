import { cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { AUDIO_TARGET_KEEPS } from "../../formats.generated";
import { makeTranslator } from "../../i18n";
import { DEFAULT_AUDIO_OPTIONS } from "../../state";
import { inspection } from "../../testing/inspection";
import { FAMILY_FIXTURES, movie, sound } from "../../testing/stageFixtures";
import { captionItems, gridColumns, gridRows, showPreview } from "../../testing/stagePreview";

afterEach(cleanup);

const t = makeTranslator("en");
const wav = (bitDepth: number | null = 24) => inspection({ format: "wav", family: "audio", audio: sound({ bitDepth }) });

describe("video stream list", () => {
  it("lists one video and two audio streams in file order with the language one of them states", () => {
    showPreview(FAMILY_FIXTURES.video, { target: "mp4" });
    expect(gridColumns()).toEqual(["Stream", "Codec", "Detail", "Language", "Length"]);
    expect(gridRows()).toEqual([
      ["Video 1", "h264", `${t("outlinePixels", { width: "1920", height: "1080" })}, 25 fps`, "", "38:31"],
      ["Audio 1", "aac", "48 kHz, Stereo", "English", "38:31"],
      ["Audio 2", "aac", "48 kHz, 6 channels", "", "38:31"],
    ]);
    expect(captionItems()).toEqual(["Streams as the file lists them: no frames or waveforms are drawn"]);
  });

  it("numbers the rows and names the focusable scroll region after the file", () => {
    showPreview(FAMILY_FIXTURES.video, { name: "trip.mov" });
    const region = document.querySelector(".factlist .data__scroll")!;
    expect(region.getAttribute("role")).toBe("region");
    expect(region.getAttribute("tabindex")).toBe("0");
    expect(region.getAttribute("aria-label")).toBe("Preview of trip.mov");
    expect([...document.querySelectorAll("tbody th[scope=row]")].map((cell) => cell.textContent)).toEqual(["1", "2", "3"]);
  });

  it("isolates codec names, clock times and stream names from the surrounding direction", () => {
    showPreview(FAMILY_FIXTURES.video, { lang: "ar" });
    const cells = [...document.querySelectorAll("tbody tr")[1].children].slice(1);
    expect(cells[0].querySelector("bdi")).not.toBeNull();
    expect(cells[1].querySelector("span[dir=ltr]")!.textContent).toBe("aac");
    expect(cells[3].querySelector("[dir=auto]")!.textContent).toBe("الإنجليزية");
    expect(cells[4].querySelector("span[dir=ltr]")!.textContent).toBe("38:31");
  });

  it("names a stream that is neither video nor audio by its place in the file", () => {
    const video = movie();
    const info = inspection({ format: "mov", family: "video", video: { ...video, streams: [{ ...video.streams[0], kind: "data", index: 4 }] } });
    showPreview(info);
    expect(gridRows()[0][0]).toBe(t("streamOther", { index: 5 }));
  });

  it("puts the icon of its kind before each name and hides it from a screen reader", () => {
    const video = movie();
    const streams = ["video", "audio", "subtitle", "data"].map((kind, index) => ({ ...video.streams[0], kind, index }));
    showPreview(inspection({ format: "mkv", family: "video", video: { ...video, streams } }));
    const icons = [...document.querySelectorAll("tbody tr")].map((row) => row.children[1].querySelector(".icon"));
    expect(icons.map((icon) => icon?.className)).toEqual(["icon icon--movie", "icon icon--music", "icon icon--badge-cc", "icon icon--file"]);
    expect(icons.every((icon) => icon?.getAttribute("aria-hidden") === "true" && icon.nextElementSibling?.tagName === "BDI")).toBe(true);
  });

  it("holds no button, link or field", () => {
    showPreview(FAMILY_FIXTURES.video);
    expect(document.querySelectorAll("button, a, input, select")).toHaveLength(0);
  });
});

describe("audio stream list", () => {
  it("lists the one stream under the audio columns", () => {
    showPreview(wav(), { target: "flac" });
    expect(gridColumns()).toEqual(["Stream", "Codec", "Sample rate", "Channels", "Length"]);
    expect(gridRows()).toEqual([["Audio 1", "PCM 24-bit", "48 kHz", "Stereo", "1:05"]]);
  });

  it("claims every sample only when the bit depth fits and nothing is set by hand", () => {
    for (const [target, keeps] of Object.entries(AUDIO_TARGET_KEEPS)) {
      const format = target === "au" ? "AU" : undefined;
      const [kept, notKept] = keeps.maxBitDepth < 64 ? [24, 32] : [keeps.maxBitDepth, keeps.maxBitDepth + 1];
      showPreview(wav(kept), { target });
      expect(captionItems()[0], target).toMatch(/keeps: every sample, the sample rate and the channels$/);
      if (format) expect(captionItems()[0]).toContain(format);
      cleanup();
      showPreview(wav(notKept), { target });
      expect(captionItems(), target).toEqual(["The stream as the file lists it: no waveform is drawn"]);
      cleanup();
    }
  });

  it("stays neutral for a 24-bit WAV going to a 16-bit companded target or a hand-set rate", () => {
    showPreview(wav(), { target: "au", audio: { ...DEFAULT_AUDIO_OPTIONS, auEncoding: "mulaw" } });
    expect(captionItems()).toEqual(["The stream as the file lists it: no waveform is drawn"]);
    cleanup();
    showPreview(wav(), { target: "flac", audio: { ...DEFAULT_AUDIO_OPTIONS, sampleRate: 44_100 } });
    expect(captionItems()).toEqual(["The stream as the file lists it: no waveform is drawn"]);
  });

  it("shows the read-back caption over the same list after a conversion", () => {
    showPreview(wav(), { target: "flac", readBack: "file" });
    expect(gridRows()).toHaveLength(1);
    expect(captionItems()).toEqual([t("readBackHeader")]);
    cleanup();
    showPreview(wav(), { target: "flac", readBack: "original" });
    expect(captionItems()).toEqual([t("captionSourceView")]);
  });
});
