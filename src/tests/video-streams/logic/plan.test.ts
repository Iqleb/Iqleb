import { describe, expect, it } from "vitest";
import { MESSAGES, makeTranslator } from "../../../i18n";
import { DEFAULT_VIDEO_SELECTION, hasStreamChoice, planMessages } from "../../../video";
import { REFUSED_PLAN, REMUX_PLAN, VIDEO } from "../fixtures";
import { TRANSLATED } from "../../../testing/locales";
const KEYS = [
  "videoStreamVideoField",
  "videoStreamAudioField",
  "videoStreamOptionVideo",
  "videoStreamOptionAudio",
  "videoStreamVideo",
  "videoStreamAudio",
  "videoStreamSubtitle",
  "videoStreamData",
  "videoStreamAttachment",
  "videoPlanTitle",
  "videoPlanRemux",
  "videoPlanLeftOut",
  "videoPlanRefusedTitle",
  "videoPlanLargeFile",
  "videoPlanLowDisk",
  "videoPlanChecking",
] as const;

describe("the plan line", () => {
  it("names the copied and the left-out streams by index", () => {
    const [plan] = planMessages(REMUX_PLAN, makeTranslator("en"));

    expect(plan.body).toBe(
      "Copies video stream 0 (H.264) and audio stream 2 (Opus) into MP4 without re-encoding. Leaves out audio stream 1 (AAC) and subtitle stream 3.",
    );
  });

  it("states a refusal in the app's own words, with the next step and no copy line", () => {
    const [plan] = planMessages(REFUSED_PLAN, makeTranslator("en"));

    expect(plan.title).toBe("This conversion would be refused");
    expect(plan.body).toBe("The chosen format can’t hold this file’s video or sound as it is, and Iqleb doesn’t re-encode it. Choose another format.");
  });

  it("adds the large-file and low-disk warnings after the plan", () => {
    const messages = planMessages(
      {
        ...REMUX_PLAN,
        warnings: [
          { code: "video-large-file", bytes: 5 * 1024 ** 3, available: null },
          { code: "video-low-disk", bytes: 2 * 1024 ** 3, available: 1024 ** 3 },
        ],
      },
      makeTranslator("en"),
    );

    expect(messages.map((message) => message.id)).toEqual(["video-plan", "video-large-file", "video-low-disk"]);
    expect(messages[1].title).toBe("This file is 5.0 GB; copying it takes a while.");
    expect(messages[2].title).toBe("The copy needs about 2.0 GB and only 1.0 GB is free where it will be written.");
  });

  it("translates instead of copying English", () => {
    for (const lang of TRANSLATED) {
      for (const key of ["videoPlanTitle", "videoPlanRemux", "videoPlanRefusedTitle"] as const) {
        expect(MESSAGES[lang][key], `${lang} ${key}`).not.toBe(MESSAGES.en[key]);
      }
    }
  });

  it("isolates every codec and size placeholder in Arabic so left-to-right text keeps its order", () => {
    const LRI = "⁦";
    const PDI = "⁩";
    for (const key of KEYS) {
      for (const name of ["codec", "size", "needed", "free"]) {
        const text = MESSAGES.ar[key];
        let from = text.indexOf(`{${name}}`);
        while (from !== -1) {
          const ends = from + name.length + 2;
          const wrapped = text[from - 1] === LRI && text[ends] === PDI;
          expect(wrapped, `${key}:${name}`).toBe(true);
          from = text.indexOf(`{${name}}`, from + 1);
        }
      }
    }
  });
});

describe("the selection", () => {
  it("sends null for a stream the user left at its default", () => {
    expect(DEFAULT_VIDEO_SELECTION).toEqual({ videoStream: null, audioStream: null });
  });

  it("offers a choice only when a kind has more than one stream", () => {
    expect(hasStreamChoice(VIDEO)).toBe(true);
    expect(hasStreamChoice({ ...VIDEO, streams: VIDEO.streams.filter((stream) => stream.index !== 2) })).toBe(false);
  });
});
