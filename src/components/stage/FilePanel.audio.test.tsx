import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { makeTranslator } from "../../i18n";
import { DEFAULT_AUDIO_OPTIONS, type AudioOptions } from "../../state";
import type { DesktopInspection, InputFormat } from "../../ipc.generated";
import { inShell, openAllSettings } from "../../testing/settingsTab";
import { filePanel } from "../../testing/stagePanels";
import { inspection } from "../../testing/inspection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

afterEach(cleanup);

const t = makeTranslator("en");

const audioInfo = (format: InputFormat, durationSeconds: number | null): DesktopInspection => inspection({
  format,
  family: "audio",
  fileBytes: 10_000_000,
  audio: {
    container: format.toUpperCase(),
    codec: "PCM",
    lossy: false,
    durationSeconds,
    sampleRate: 44_100,
    channels: 2,
    bitDepth: 16,
    bitrateBps: null,
    tagCount: 0,
  },
});

function renderReady(format: InputFormat, target: string, audio: AudioOptions = DEFAULT_AUDIO_OPTIONS, durationSeconds: number | null = 60) {
  const onConvert = vi.fn();
  const setAudio = vi.fn();
  render(
    inShell(
      filePanel({ name: "ready", path: `song.${format}`, info: audioInfo(format, durationSeconds), sheet: null }, {}, { target, audio, setAudio, onConvert }),
    ),
  );
  openAllSettings();
  return { onConvert, setAudio };
}

const convertButton = () => screen.getByRole("button", { name: t("convert") }) as HTMLButtonElement;
const CHOOSE_A_SETTING = "Choose a setting in Inspect to write it again with that change.";

describe("FilePanel audio options", () => {
  it("shows the options panel for an audio target and converts without a same-format notice", () => {
    const { onConvert, setAudio } = renderReady("wav", "flac");
    expect(screen.queryByText(CHOOSE_A_SETTING)).toBeNull();
    fireEvent.change(screen.getByLabelText(t("audioFlacLevel")), { target: { value: "8" } });
    expect(setAudio).toHaveBeenCalledWith({ ...DEFAULT_AUDIO_OPTIONS, flacLevel: 8 });
    fireEvent.click(convertButton());
    expect(onConvert).toHaveBeenCalledOnce();
  });

  it("holds same-format output until an option is chosen and describes why on the button", () => {
    renderReady("wav", "wav");
    const button = convertButton();
    expect(button.getAttribute("aria-disabled")).toBe("true");
    expect(button.getAttribute("aria-description")).toBe(t("convertChooseFormat"));
    const token = document.getElementById(button.getAttribute("aria-describedby") ?? "")!;
    expect(token.dataset.tone).toBe("loss");
    fireEvent.click(token);
    expect(screen.getByRole("dialog").textContent).toContain(CHOOSE_A_SETTING);
    cleanup();

    renderReady("wav", "wav", { ...DEFAULT_AUDIO_OPTIONS, sampleRate: 22_050 });
    expect(convertButton().hasAttribute("aria-disabled")).toBe(false);
    expect(screen.queryByText(CHOOSE_A_SETTING)).toBeNull();
  });

  it("tells an M4A file to go to another format, as M4A has no setting to change", () => {
    renderReady("m4a", "m4a");
    const button = convertButton();
    expect(button.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(document.getElementById(button.getAttribute("aria-describedby") ?? "")!);
    const said = screen.getByRole("dialog").textContent;
    expect(said).toContain("Choose another format to convert it.");
    expect(said).not.toContain(CHOOSE_A_SETTING);
  });

  it("converts CAF to CAF, which needs no setting", () => {
    const { onConvert } = renderReady("caf", "caf");
    fireEvent.click(convertButton());
    expect(onConvert).toHaveBeenCalledOnce();
  });

  it("estimates the time from the recording's duration", () => {
    renderReady("wav", "flac", DEFAULT_AUDIO_OPTIONS, 3600);
    expect(document.querySelector(".bar__estimate")?.textContent).toBeTruthy();
    cleanup();
    renderReady("wav", "flac", DEFAULT_AUDIO_OPTIONS, null);
    expect(document.querySelector(".bar__estimate")).toBeNull();
  });

  it("gives no time for a conversion to the file's own format until a setting makes it possible", () => {
    renderReady("wav", "wav", DEFAULT_AUDIO_OPTIONS, 3600);
    expect(document.querySelector(".bar__estimate")).toBeNull();
    cleanup();
    renderReady("wav", "wav", { ...DEFAULT_AUDIO_OPTIONS, channels: 1 }, 3600);
    expect(document.querySelector(".bar__estimate")?.textContent).toBeTruthy();
  });
});
