import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { VideoOptions } from "../../../components/options/VideoOptions";
import { I18nContext } from "../../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../../i18n";
import { DEFAULT_VIDEO_SELECTION } from "../../../video";
import { VIDEO } from "../fixtures";
import { TRANSLATED } from "../../../testing/locales";

afterEach(cleanup);

function renderOptions(video = VIDEO, lang: Lang = "en") {
  const setSelection = vi.fn();
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <VideoOptions video={video} planned selection={DEFAULT_VIDEO_SELECTION} setSelection={setSelection} />
    </I18nContext.Provider>,
  );
  return setSelection;
}

describe("VideoOptions", () => {
  it("offers only the kind that has more than one stream", () => {
    renderOptions();

    expect(screen.queryByRole("combobox", { name: "Video stream" })).toBeNull();
    const audio = screen.getByRole("combobox", { name: "Audio stream" });
    expect(audio).toHaveProperty("value", "1");
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Stream 1: AAC, 48,000 Hz, 2 ch",
      "Stream 2: Opus, 48,000 Hz, 6 ch",
    ]);
  });

  it("renders nothing when there is nothing to choose", () => {
    renderOptions({ ...VIDEO, streams: VIDEO.streams.filter((stream) => stream.index !== 2) });

    expect(screen.queryByRole("combobox")).toBeNull();
  });

  it("reports the chosen stream by its container index and keeps the other choice", () => {
    const setSelection = renderOptions();

    fireEvent.change(screen.getByRole("combobox", { name: "Audio stream" }), { target: { value: "2" } });

    expect(setSelection).toHaveBeenCalledWith({ videoStream: null, audioStream: 2 });
  });

  it("points the select at the plan line", () => {
    renderOptions();

    expect(screen.getByRole("combobox", { name: "Audio stream" }).getAttribute("aria-describedby")).toBe(
      "video-plan",
    );
  });

  it("is reachable and operable from the keyboard because it uses native selects", () => {
    renderOptions();
    const select = screen.getByRole("combobox", { name: "Audio stream" }) as HTMLSelectElement;

    select.focus();

    expect(document.activeElement).toBe(select);
    expect(select.tabIndex).toBe(0);
    expect(select.disabled).toBe(false);
  });

  it.each(TRANSLATED)("labels the select in %s", (lang) => {
    renderOptions(VIDEO, lang);
    const t = makeTranslator(lang);

    expect(screen.getByRole("combobox", { name: t("videoStreamAudioField") })).toBeTruthy();
  });
});
