import { describe, expect, it } from "vitest";
import { LANGS, MESSAGES, makeTranslator } from "./i18n";
import { foundMessages } from "./messages";
import type { NoteDetail } from "./ipc.generated";

const note = (over: Partial<NoteDetail> & Pick<NoteDetail, "kind">): NoteDetail => ({ key: null, columns: [], count: null, ...over });

const CONSTRUCT_KEYS = [
  "header-text", "cue-id", "cue-settings", "note-block", "style-block", "region-block", "untimed-block",
  "class-span", "voice-span", "language-span", "ruby", "timestamp-tag", "style-class", "unknown-tag",
  "position-tag", "font-tag", "coordinates", "italic", "bold", "underline",
  "comment", "inline-comment", "script-info", "style-definition", "style-name", "layer", "colour", "font-override",
  "karaoke", "drawing", "fade", "textless-event", "embedded-section",
  "word-timestamp", "id-tag", "silence-marker", "untimed-line", "end-time", "joined-lines", "control-character",
  "metadata", "region", "styling",
];
const TIMING_KEYS = ["zero-duration", "negative-duration", "out-of-order", "overlapping", "derived-end", "offset", "offset-clamped"];

const pascal = (key: string) => key.split("-").map((part) => part.charAt(0).toUpperCase() + part.slice(1)).join("");

const voiceAndSettings = [
  note({ kind: "captionConstructsDropped", key: "voice-span", count: 2 }),
  note({ kind: "captionConstructsDropped", key: "cue-settings", count: 5 }),
];

describe.each(LANGS.map((language) => language.code))("caption notices in %s", (lang) => {
  const t = makeTranslator(lang);
  const en = makeTranslator("en");

  it("names every construct with its count in one translated notice", () => {
    const messages = foundMessages(voiceAndSettings, t);
    expect(messages.map((message) => message.id)).toEqual(["caption-constructs-dropped"]);
    const [message] = messages;
    const voice = t("captionConstructVoiceSpan");
    const settings = t("captionConstructCueSettings");
    expect(message.body).toContain(t("captionItem", { name: voice, times: 2 }));
    expect(message.body).toContain(t("captionItem", { name: settings, times: 5 }));
    if (lang !== "en") expect(message.title).not.toBe(foundMessages(voiceAndSettings, en)[0].title);
  });

  it("reports odd timing as its own notice", () => {
    const messages = foundMessages(
      [note({ kind: "captionTimingKept", key: "overlapping", count: 3 }), note({ kind: "captionTimingKept", key: "zero-duration", count: 1 })],
      t,
    );
    expect(messages.map((message) => message.id)).toEqual(["caption-timing-kept"]);
    expect(messages[0].body).toContain(t("captionItem", { name: t("captionTimingOverlapping"), times: 3 }));
    expect(messages[0].body).toContain(t("captionItem", { name: t("captionTimingZeroDuration"), times: 1 }));
  });

  it("reports rounded times as their own translated notice", () => {
    const [message] = foundMessages([note({ kind: "captionTimesRounded", key: "centisecond", count: 4 })], t);
    expect(message.id).toBe("caption-times-rounded");
    expect(message.title).toBe(t("noticeCaptionRoundedTitle"));
    expect(message.body).toBe(t("noticeCaptionRoundedBody"));
  });

  it("reports text that will be read as formatting as its own notice", () => {
    const [message] = foundMessages([note({ kind: "captionTextAsMarkup", key: "SRT", count: 2 })], t);
    expect(message.id).toBe("caption-text-as-markup");
    expect(message.title).toBe(t("noticeCaptionMarkupTitle"));
    expect(message.body).toBe(t("noticeCaptionMarkupBody"));
  });

  it("names a time and not formatting for text that an LRC player drops", () => {
    const [message] = foundMessages([note({ kind: "captionTextAsMarkup", key: "LRC", count: 2 })], t);
    expect(message.id).toBe("caption-text-as-markup");
    expect(message.body).toBe(t("noticeCaptionWordTimeBody"));
    expect(message.body).toContain("<00:05.00>");
  });

  it("explains the cue split when SBV text looks like timing", () => {
    const [message] = foundMessages([note({ kind: "captionTextAsMarkup", key: "SBV", count: 2 })], t);
    expect(message.title).toBe(t("noticeCaptionSbvTitle"));
    expect(message.body).toBe(t("noticeCaptionSbvBody"));
    expect(message.body).toContain("0:00:07.000,0:00:08.000");
  });

  it("shows both notices together", () => {
    const both = [...voiceAndSettings, note({ kind: "captionTimingKept", key: "out-of-order", count: 1 })];
    expect(foundMessages(both, t).map((message) => message.id)).toEqual(["caption-constructs-dropped", "caption-timing-kept"]);
  });

  it("falls back to the raw key for a construct this build does not name", () => {
    const [message] = foundMessages([note({ kind: "captionConstructsDropped", key: "future-thing", count: 1 })], t);
    expect(message.body).toContain("future-thing");
  });
});

describe("caption notice keys", () => {
  it.each(LANGS.map((language) => language.code))("name every engine construct and timing kind in %s", (lang) => {
    const table = MESSAGES[lang] as Record<string, string>;
    const missing = [
      ...CONSTRUCT_KEYS.map((key) => `captionConstruct${pascal(key)}`),
      ...TIMING_KEYS.map((key) => `captionTiming${pascal(key)}`),
    ].filter((key) => !table[key]);
    expect(missing).toEqual([]);
  });
});
