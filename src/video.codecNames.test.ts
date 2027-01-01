import { describe, expect, it } from "vitest";
import { makeTranslator } from "./i18n";
import type { VideoPlan } from "./ipc.generated";
import { CODES } from "./testing/locales";
import { planMessages } from "./video";

const plan = {
  outcome: "remux",
  target: "MP4",
  copies: [
    { index: 0, kind: "video", codec: "V_THEORA" },
    { index: 1, kind: "audio", codec: "A_TRUEHD" },
  ],
  leftOut: [],
  warnings: [],
} as unknown as VideoPlan;

describe("the plan of a video conversion", () => {
  it.each(CODES)("names a stream's codec, not the container's code for it, in %s", (lang) => {
    const body = planMessages(plan, makeTranslator(lang))[0].body!;
    expect(body).toContain("Theora");
    expect(body).toContain("Dolby TrueHD");
    expect(body).not.toMatch(/V_|A_/);
  });
});
