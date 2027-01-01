import { describe, expect, it } from "vitest";
import { beforeConvert } from "./beforeConvert";
import { targetsFor } from "./formats";
import { makeTranslator } from "./i18n";
import { dropRefusal } from "./onDrop";
import type { Routes } from "./targets";
import type { DesktopInspection } from "./ipc.generated";
import { DEFAULT_AUDIO_OPTIONS } from "./state";
import { inspection, picture, streams } from "./testing/inspection";

const t = makeTranslator("en");
const dropped = (info: DesktopInspection, path = "/d/file", audio = DEFAULT_AUDIO_OPTIONS) => ({ path, info, audio });
const on = (from: string, to: string): Routes => ({ [from]: { to, updatedAt: 1, onDrop: true } });

describe("dropRefusal", () => {
  it("lets a dropped file convert to its remembered target when the switch is on", () => {
    expect(dropRefusal(dropped(inspection()), "parquet", on("csv", "parquet"), t)).toBeNull();
  });

  it("refuses when the kind has no remembered route or its switch is off", () => {
    expect(dropRefusal(dropped(inspection()), "parquet", {}, t)).toBe("off");
    expect(dropRefusal(dropped(inspection()), "parquet", { csv: { to: "parquet", updatedAt: 1 } }, t)).toBe("off");
    expect(dropRefusal(dropped(inspection({ format: "tsv" })), "parquet", on("csv", "parquet"), t)).toBe("off");
    expect(dropRefusal(dropped(inspection({ format: "toString" as never })), "parquet", on("csv", "parquet"), t)).toBe("off");
  });

  it("refuses without a target", () => {
    expect(dropRefusal(dropped(inspection()), "", on("csv", "parquet"), t)).toBe("no-target");
  });

  it("refuses when the proposed target is not the remembered one", () => {
    expect(dropRefusal(dropped(inspection()), "xlsx", on("csv", "parquet"), t)).toBe("other-target");
  });

  it("refuses a remembered target the file's kind no longer offers", () => {
    expect(targetsFor("csv")).not.toContain("png");
    expect(dropRefusal(dropped(inspection()), "png", on("csv", "png"), t)).toBe("not-offered");
  });

  it("refuses a route in beta", () => {
    expect(dropRefusal(dropped(inspection()), "pdf", on("csv", "pdf"), t)).toBe("beta");
  });

  it("refuses a video file, whose plan is not known when it is dropped", () => {
    const info = inspection({ format: "mp4", family: "video", video: streams("video", "audio") });
    expect(dropRefusal(dropped(info), "mkv", on("mp4", "mkv"), t)).toBe("video");
    expect(dropRefusal(dropped({ ...info, video: undefined }), "mkv", on("mp4", "mkv"), t)).toBe("beta");
  });

  it("refuses a text that fits two encodings until the person has chosen one", () => {
    const choice = (name: string) => ({ name, value: name, line: "Gy\u0151r" });
    const textReading = { encodingChoices: [choice("Windows-1252"), choice("Windows-1250")] } as DesktopInspection["textReading"];
    expect(dropRefusal(dropped(inspection({ textReading })), "parquet", on("csv", "parquet"), t)).toBe("encoding-choice");
  });

  it("refuses an audio file kept in its own format until an audio option is chosen", () => {
    const info = inspection({ format: "flac", family: "audio" });
    expect(dropRefusal(dropped(info, "/d/song.flac"), "flac", on("flac", "flac"), t)).toBe("audio-choice");
    expect(dropRefusal(dropped(info, "/d/song.flac", { ...DEFAULT_AUDIO_OPTIONS, sampleRate: 44100 }), "flac", on("flac", "flac"), t)).toBe("beta");
    expect(dropRefusal(dropped(info, "/d/song.flac"), "wav", on("flac", "wav"), t)).toBe("beta");
  });

  it("refuses a conversion that would lose something the person has not seen", () => {
    const info = inspection({ format: "gif", family: "image", image: { ...picture!, frames: 4 } });
    expect(beforeConvert({ info, target: "png", allFrames: false }, t).some((message) => message.tone === "loss")).toBe(true);
    expect(dropRefusal(dropped(info), "png", on("gif", "png"), t)).toBe("loss");
    expect(dropRefusal(dropped({ ...info, image: picture }), "png", on("gif", "png"), t)).toBeNull();
  });
});
