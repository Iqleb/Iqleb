import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render } from "@testing-library/react";
import { I18nContext } from "../../hooks/useI18n";
import { LANGS, makeTranslator, type Lang } from "../../i18n";
import { DEFAULT_AUDIO_OPTIONS, type Phase } from "../../state";
import type { DesktopInspection, InputFormat } from "../../ipc.generated";
import { channelsName, codecName, kilohertz } from "../../stageFacts";
import { filePanel } from "../../testing/stagePanels";
import { inspection } from "../../testing/inspection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

afterEach(cleanup);

const noop = () => {};

const audioInfo = (format: InputFormat, over: Partial<NonNullable<DesktopInspection["audio"]>> = {}): DesktopInspection => inspection({
  format,
  family: "audio",
  fileBytes: 48_228,
  audio: {
    container: format.toUpperCase(),
    codec: "PCM",
    lossy: false,
    durationSeconds: 65,
    sampleRate: 44_100,
    channels: 2,
    bitDepth: 16,
    bitrateBps: null,
    tagCount: 0,
    ...over,
  },
});

function renderPanel(phase: Phase, lang: Lang = "en") {
  if (phase.name !== "ready" && phase.name !== "converting" && phase.name !== "done") throw new Error("phase");
  return render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      {filePanel(phase, {}, {
        target: "flac",
        audio: DEFAULT_AUDIO_OPTIONS,
        setAudio: noop,
        onAgain: undefined,
      })}
    </I18nContext.Provider>,
  );
}

const ready = (info: DesktopInspection): Phase => ({ name: "ready", path: "song.wav", info, sheet: null });
const metaOf = (container: HTMLElement) =>
  [...container.querySelectorAll(".meta li")].map((li) => li.textContent);

describe("FilePanel audio file", () => {
  it("lists length, size, codec with bit depth, sample rate and channels instead of a column count", () => {
    const { container } = renderPanel(ready(audioInfo("wav")));
    expect(metaOf(container)).toEqual(["WAV", "1:05", "47.1 KB", "PCM 16-bit", "44.1 kHz", "Stereo"]);
  });

  it("leaves out the bit depth and the duration a file does not declare", () => {
    const { container } = renderPanel(ready(audioInfo("flac", { bitDepth: null, durationSeconds: null, channels: 1 })));
    expect(metaOf(container)).toEqual(["FLAC", "47.1 KB", "PCM", "44.1 kHz", "Mono"]);
  });

  it("shows the same facts for an M4A file", () => {
    const { container } = renderPanel(ready(audioInfo("m4a", { codec: "AAC", lossy: true, bitDepth: null })));
    expect(metaOf(container)).toEqual(["M4A", "1:05", "47.1 KB", "AAC", "44.1 kHz", "Stereo"]);
  });

  it("lists the one stream and no column or row count", () => {
    const { container } = renderPanel(ready(audioInfo("aiff")));
    expect(container.querySelectorAll("table")).toHaveLength(1);
    expect([...container.querySelectorAll("table.grid tbody td")].map((cell) => cell.textContent)).toEqual([
      "Audio 1", "PCM 16-bit", "44.1 kHz", "Stereo", "1:05",
    ]);
    expect(container.textContent).not.toMatch(/columns?\b|\brows?\b/);
  });

  it("words the meta line in every language without a column count", () => {
    for (const { code: lang } of LANGS) {
      const t = makeTranslator(lang);
      const { container } = renderPanel(ready(audioInfo("wav")), lang);
      const items = metaOf(container);
      expect(items.slice(3)).toEqual([codecName("PCM", 16, t), kilohertz(44_100, t), channelsName(2, t)]);
      expect(items).not.toContain(t("columnCount", { count: 0 }));
      cleanup();
    }
  });

  it("counts no rows while converting and names the output when done", () => {
    const info = audioInfo("wav");
    const converting = renderPanel({
      name: "converting", path: "song.wav", info, to: "flac", operationId: "op", rows: 0, percent: null,
      stage: null, completedPages: null, totalPages: null, cancelRequested: false,
    });
    expect(converting.container.textContent).not.toMatch(/\brows?\b/);
    cleanup();
    const done = renderPanel({
      name: "done", path: "song.wav", info, to: "flac", elapsedMs: 1200,
      outcome: { rows: 0, inputBytes: 100, outputBytes: 50, durationMs: 1, outputPath: "out/song.flac", document: null },
    });
    expect(done.container.querySelector(".filename")?.textContent).toBe("song.flac");
    expect(done.container.querySelector(".bar__state")?.textContent).toBe("Converted to FLAC");
    expect(done.container.textContent).not.toMatch(/\brows?\b/);
  });
});
