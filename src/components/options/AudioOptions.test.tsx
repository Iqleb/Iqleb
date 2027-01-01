import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { AudioOptions } from "./AudioOptions";
import { I18nContext } from "../../hooks/useI18n";
import { audioControlsFor } from "../../formats";
import { makeTranslator, type Lang } from "../../i18n";
import { DEFAULT_AUDIO_OPTIONS, type AudioControl } from "../../state";
import { CODES } from "../../testing/locales";

afterEach(cleanup);

function renderPanel(controls: readonly AudioControl[], lang: Lang = "en") {
  const setOptions = vi.fn();
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <AudioOptions
        controls={controls}
        options={DEFAULT_AUDIO_OPTIONS}
        setOptions={setOptions}
      />
    </I18nContext.Provider>,
  );
  return setOptions;
}

const t = makeTranslator("en");

describe("AudioOptions", () => {
  it("shows exactly the controls each audio target declares", () => {
    renderPanel(audioControlsFor("wav"));
    expect(screen.getByLabelText(t("audioSampleRate"))).toBeTruthy();
    expect(screen.getByLabelText(t("audioChannels"))).toBeTruthy();
    expect(screen.queryByLabelText(t("audioFlacLevel"))).toBeNull();
    expect(screen.queryByLabelText(t("audioQuality"))).toBeNull();
    cleanup();

    renderPanel(audioControlsFor("flac"));
    expect(screen.getAllByRole("combobox")).toHaveLength(3);
    expect(screen.getByLabelText(t("audioFlacLevel"))).toBeTruthy();
    expect(screen.queryByLabelText(t("audioQuality"))).toBeNull();
  });

  it("offers the three AU encodings the core accepts, PCM first, only for the AU target", () => {
    const setOptions = renderPanel(audioControlsFor("au"));
    expect(screen.getAllByRole("combobox")).toHaveLength(1);
    const encoding = screen.getByLabelText(t("audioAuEncoding")) as HTMLSelectElement;
    expect([...encoding.options].map((o) => o.value)).toEqual(["pcm", "mulaw", "alaw"]);
    expect([...encoding.options].map((o) => o.textContent)).toEqual([
      t("audioAuEncodingPcm"),
      t("audioAuEncodingMulaw"),
      t("audioAuEncodingAlaw"),
    ]);
    expect(encoding.value).toBe("pcm");
    fireEvent.change(encoding, { target: { value: "mulaw" } });
    expect(setOptions).toHaveBeenLastCalledWith({ ...DEFAULT_AUDIO_OPTIONS, auEncoding: "mulaw" });
    fireEvent.change(encoding, { target: { value: "pcm" } });
    expect(setOptions).toHaveBeenLastCalledWith({ ...DEFAULT_AUDIO_OPTIONS, auEncoding: "pcm" });
    cleanup();

    renderPanel(audioControlsFor("flac"));
    expect(screen.queryByLabelText(t("audioAuEncoding"))).toBeNull();
  });

  it("renders nothing for a target without audio options", () => {
    const { container } = render(
      <AudioOptions
        controls={audioControlsFor("parquet")}
        options={DEFAULT_AUDIO_OPTIONS}
        setOptions={vi.fn()}
      />,
    );
    expect(container.innerHTML).toBe("");
  });

  it("offers a quality control only when a route declares one", () => {
    const setOptions = renderPanel(["quality"]);
    const quality = screen.getByLabelText(t("audioQuality")) as HTMLSelectElement;
    expect([...quality.options].map((o) => o.value)).toEqual(["", "small", "balanced", "high"]);
    fireEvent.change(quality, { target: { value: "high" } });
    expect(setOptions).toHaveBeenCalledWith({ ...DEFAULT_AUDIO_OPTIONS, quality: "high" });
  });

  it("starts at the source values and reports numeric choices", () => {
    const setOptions = renderPanel(audioControlsFor("flac"));
    const rate = screen.getByLabelText(t("audioSampleRate")) as HTMLSelectElement;
    expect(rate.value).toBe("");
    expect(rate.options[0].textContent).toBe(t("audioKeepSource"));
    fireEvent.change(rate, { target: { value: "48000" } });
    expect(setOptions).toHaveBeenLastCalledWith({ ...DEFAULT_AUDIO_OPTIONS, sampleRate: 48_000 });
    fireEvent.change(screen.getByLabelText(t("audioChannels")), { target: { value: "1" } });
    expect(setOptions).toHaveBeenLastCalledWith({ ...DEFAULT_AUDIO_OPTIONS, channels: 1 });
    fireEvent.change(screen.getByLabelText(t("audioFlacLevel")), { target: { value: "0" } });
    expect(setOptions).toHaveBeenLastCalledWith({ ...DEFAULT_AUDIO_OPTIONS, flacLevel: 0 });
    fireEvent.change(rate, { target: { value: "" } });
    expect(setOptions).toHaveBeenLastCalledWith(DEFAULT_AUDIO_OPTIONS);
  });

  it.each(CODES)("labels the AU encoding control in %s", (lang) => {
    renderPanel(audioControlsFor("au"), lang);
    const tr = makeTranslator(lang);
    expect(screen.getByLabelText(tr("audioAuEncoding")).tagName).toBe("SELECT");
    const labels = screen.getAllByRole("option").map((option) => option.textContent);
    expect(labels).toEqual([tr("audioAuEncodingPcm"), tr("audioAuEncodingMulaw"), tr("audioAuEncodingAlaw")]);
    expect(new Set(labels).size).toBe(3);
    expect(labels.every((label) => label !== undefined && label.length > 0)).toBe(true);
  });

  it.each(CODES)("labels every control in %s", (lang) => {
    renderPanel(audioControlsFor("flac"), lang);
    const tr = makeTranslator(lang);
    for (const key of ["audioSampleRate", "audioChannels", "audioFlacLevel"] as const) {
      expect(screen.getByLabelText(tr(key)).tagName).toBe("SELECT");
    }
    const options = screen.getAllByRole("option").map((option) => option.textContent);
    expect(options).toContain(tr("audioHertz", { rate: 44_100 }));
  });
});
