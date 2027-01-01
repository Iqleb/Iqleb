import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));

import { LANGS, makeTranslator, type Lang } from "../../i18n";
import type { FolderPlan as Plan } from "../../ipc.generated";
import { DEFAULT_AUDIO_OPTIONS, type AudioOptions } from "../../state";
import { PLAN, cancelled, folderPlan, handlers, ok, running } from "../../testing/folderPlan";
import { Stage } from "../../testing/stagePanels";
import { backToChoose, openPlan, planItems, planSettingIds, type PlanPhase } from "./model";

afterEach(cleanup);

const SOUND: Plan = {
  root: "/d/sound",
  files: ["a", "b"].map((name) => ({ path: `/d/sound/${name}.mp3`, rel: `${name}.mp3`, bytes: 30, format: "mp3", family: "audio" })),
};
const LEFT_OVER: AudioOptions = { ...DEFAULT_AUDIO_OPTIONS, sampleRate: 16_000, channels: 1 };
const to = (target: string): PlanPhase => ({ ...openPlan("/d/sound", SOUND, {}), kinds: { mp3: target } });

const show = (target: string, audio: AudioOptions, lang: Lang = "en") => {
  const setAudio = vi.fn();
  render(<Stage lang={lang}>{folderPlan(to(target), handlers(), { audio, setAudio })}</Stage>);
  return setAudio;
};
const planLine = () => document.querySelector<HTMLButtonElement>(".planline")!;
const words = (selector = "") => [...planLine().querySelectorAll(`.planline__part${selector}`)].map((part) => part.textContent);

describe("the sound settings of a folder run", () => {
  it("are listed when a target uses them", () => {
    expect(planSettingIds(planItems(to("wav")), SOUND)).toEqual(["sampleRate", "channels"]);
    expect(planSettingIds(planItems(to("flac")), SOUND)).toEqual(["sampleRate", "channels", "flacLevel"]);
    expect(planSettingIds(planItems(openPlan("/d/shoot", PLAN, {})), PLAN).filter((id) => id === "sampleRate" || id === "channels")).toEqual([]);
  });

  it.each(LANGS.map(({ code }) => code))("are named beside Convert when an earlier file left them changed, in %s", (lang) => {
    const t = makeTranslator(lang);
    show("wav", LEFT_OVER, lang);
    expect(words("[data-set]")).toEqual([t("audioHertz", { rate: 16_000 }), t("channelsMono")]);
    expect(words()).toEqual([...words("[data-set]"), ...words("[data-place]"), "WAV"]);
    expect(words("[data-place]")).toEqual([t("planNextToOriginal")]);
    expect(planLine().getAttribute("aria-label")).toContain(t("planSetByYou", { part: t("channelsMono") }));
  });

  it("show the leftover values in the folder's settings, and Reset puts both back", () => {
    const setAudio = show("wav", LEFT_OVER);
    fireEvent.click(planLine());
    const settings = screen.getByRole("dialog", { name: "Settings for this folder" });
    expect(within(settings).getByRole<HTMLSelectElement>("combobox", { name: /^Sample rate/ }).value).toBe("16000");
    expect(within(settings).getByRole<HTMLSelectElement>("combobox", { name: /^Channels/ }).value).toBe("1");
    fireEvent.click(within(settings).getByRole("button", { name: "Reset" }));
    expect(setAudio).toHaveBeenCalledExactlyOnceWith(DEFAULT_AUDIO_OPTIONS);
  });

  it("add no words while they are at their defaults", () => {
    show("wav", DEFAULT_AUDIO_OPTIONS);
    expect(words("[data-set]")).toEqual([]);
    expect(words()).toEqual(["Next to the original", "WAV"]);
    fireEvent.click(planLine());
    expect(screen.getByRole<HTMLSelectElement>("combobox", { name: "Sample rate" }).value).toBe("");
    expect(screen.queryByRole("button", { name: "Reset" })).toBeNull();
  });

  it("are named and listed for the files still to convert, whatever the files already converted use", () => {
    const files: Plan["files"] = [...SOUND.files, { path: "/d/sound/c.flac", rel: "c.flac", bytes: 30, format: "flac", family: "audio" }];
    const phase = { ...openPlan("/d/sound", { ...SOUND, files }, {}), kinds: { mp3: "wav", flac: "m4a" } };
    const tried = running(phase, [cancelled("/d/sound/a.mp3"), cancelled("/d/sound/b.mp3"), ok("/d/sound/c.flac")], true);
    render(<Stage>{folderPlan(backToChoose(tried), handlers(), { audio: LEFT_OVER })}</Stage>);
    expect(words("[data-set]")).toEqual(["16,000 Hz", "Mono"]);
    fireEvent.click(planLine());
    expect(screen.getByRole<HTMLSelectElement>("combobox", { name: /^Sample rate/ }).value).toBe("16000");
  });

  it("are not named for a target that does not use them", () => {
    show("m4a", LEFT_OVER);
    expect(words("[data-set]")).toEqual([]);
  });
});
