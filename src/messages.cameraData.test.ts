import { describe, expect, it } from "vitest";
import { beforeConvert, whatChanged } from "./beforeConvert";
import { LANGS, makeTranslator } from "./i18n";
import type { ConvertOutcome, NoteDetail } from "./ipc.generated";
import { backgroundFacts, batchRowMessages } from "./messages";
import { inspection, picture } from "./testing/inspection";

const t = makeTranslator("en");
const notCarried: NoteDetail = { kind: "cameraDataNotCarried", key: null, columns: [], count: null };
const input = { info: inspection({ format: "jpeg", family: "image", image: picture }), target: "png", allFrames: false };
const written = (noteDetails: NoteDetail[]): ConvertOutcome => ({ rows: 0, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "/d/photo.png", noteDetails });

describe("camera, date and place that are not carried", () => {
  it("is said once as information after the conversion", () => {
    expect(beforeConvert(input, t)).toEqual([]);
    expect(whatChanged(input, written([notCarried]), t)).toEqual([
      {
        id: "camera-data-not-carried",
        title: "Picture details (EXIF) were left out",
        body: "Camera, date and place are not copied to the new file.",
        tone: "note",
      },
    ]);
  });

  it("is absent for a picture without them", () => {
    expect(whatChanged(input, written([]), t)).toEqual([]);
  });

  it("is said on a batch row, and the engine's English sentence is not shown beside it", () => {
    const note = "EXIF data, such as camera, date and place, is not carried into the output.";
    expect(batchRowMessages([notCarried], [], t, "photo.jpg").map((message) => message.id)).toEqual(["camera-data-not-carried"]);
    expect(backgroundFacts([note], [notCarried], t)).toEqual([]);
  });

  it.each(LANGS.map((language) => language.code))("names EXIF in %s", (lang) => {
    const [message] = whatChanged(input, written([notCarried]), makeTranslator(lang));
    expect(message?.title).toContain("EXIF");
    expect(message?.body).toBeTruthy();
  });
});
