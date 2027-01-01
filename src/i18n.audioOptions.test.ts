import { expect, it } from "vitest";
import { MESSAGES } from "./i18n";
import { TRANSLATED } from "./testing/locales";

it("translates the audio wording instead of copying English", () => {
  for (const lang of TRANSLATED) {
    expect(MESSAGES[lang].audioQuality).not.toBe(MESSAGES.en.audioQuality);
    expect(MESSAGES[lang].noticeAudioSameFormatBody).not.toBe(MESSAGES.en.noticeAudioSameFormatBody);
  }
});
