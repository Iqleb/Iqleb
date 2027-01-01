import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { makeTranslator } from "../../i18n";
import { DEFAULT_AUDIO_OPTIONS, NO_DIALECT } from "../../state";
import type { DesktopInspection, InputFormat, NoteDetail } from "../../ipc.generated";
import { inShell, openAllSettings } from "../../testing/settingsTab";
import { filePanel } from "../../testing/stagePanels";
import { inspection } from "../../testing/inspection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

afterEach(cleanup);

const noop = () => {};
const t = makeTranslator("en");

const captionInfo = (format: InputFormat, noteDetails: NoteDetail[]): DesktopInspection => inspection({
  format,
  family: "subtitle",
  fileBytes: 2_000,
  noteDetails,
});

function renderReady(format: InputFormat, noteDetails: NoteDetail[] = []) {
  const applyDialect = vi.fn();
  render(
    inShell(
      filePanel({ name: "ready", path: `clip.${format}`, info: captionInfo(format, noteDetails), sheet: null }, {}, { target: "vtt", audio: DEFAULT_AUDIO_OPTIONS, setAudio: noop, applyDialect }),
    ),
  );
  openAllSettings();
  return { applyDialect };
}

describe("FilePanel captions", () => {
  it.each(["srt", "vtt"] as const)("offers only the text encoding for a .%s input and applies it", (format) => {
    const { applyDialect } = renderReady(format);
    expect(screen.queryByLabelText(t("delimiter"))).toBeNull();
    fireEvent.change(screen.getByLabelText(t("inputEncoding")), { target: { value: "windows-1256" } });
    expect(applyDialect).toHaveBeenCalledWith({ ...NO_DIALECT, encoding: "windows-1256" });
  });
});
