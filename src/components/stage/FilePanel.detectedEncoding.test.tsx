import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { makeTranslator } from "../../i18n";
import { NO_DIALECT, type Dialect } from "../../state";
import type { DesktopInspection } from "../../ipc.generated";
import { inShell, openAllSettings } from "../../testing/settingsTab";
import { filePanel } from "../../testing/stagePanels";
import { inspection } from "../../testing/inspection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

afterEach(cleanup);

const noop = () => {};
const t = makeTranslator("en");

function fileInfo(over: Partial<DesktopInspection>): DesktopInspection {
  return inspection({
    format: "lrc",
    family: "subtitle",
    fileBytes: 40,
    textReading: { delimiter: null, delimiterSource: "chosen", encoding: "Windows-1256", encodingSource: "detected" },
    ...over,
  });
}

function show(path: string, info: DesktopInspection, applyDialect: (next: Dialect) => void = noop) {
  render(
    inShell(
      filePanel({ name: "ready", path, info, sheet: null }, {}, { target: "srt", textOptionsOpen: false, applyDialect }),
    ),
  );
  openAllSettings();
}

describe("FilePanel detected code page", () => {
  it("gives a lyrics file read in a detected code page a text encoding choice and no separator field", () => {
    show("song.lrc", fileInfo({}));

    expect(screen.getByText("In use: Windows-1256 (detected)")).toBeTruthy();
    expect(screen.getByLabelText("Text encoding")).toBeTruthy();
    expect(screen.queryByLabelText(t("delimiter"))).toBeNull();
  });

  it("names the detected code page above a plain-text preview", () => {
    const document = {
      sections: 1,
      paragraphs: 1,
      runs: 1,
      headings: 0,
      tables: 0,
      images: 0,
      hyperlinks: 0,
      headerParagraphs: 0,
      footerParagraphs: 0,
      characters: 5,
      textPreview: "مرحبا",
      diagnostics: [],
    };
    show("letter.txt", fileInfo({ format: "plaintext", family: "document", document }));

    expect(screen.getAllByText("Read as Windows-1256")[0]).toBeTruthy();
    expect(screen.getByText("In use: Windows-1256 (detected)")).toBeTruthy();
  });

  it("offers no text options for a lyrics file that is UTF-8", () => {
    show("song.lrc", fileInfo({ textReading: null }));

    expect(screen.queryByText("Text options")).toBeNull();
  });

  it("reads the file again with the code page whose line is picked in the notice", () => {
    const applyDialect = vi.fn();
    const encodingChoices = [
      { value: "windows-1252", name: "Windows-1252", line: "1,Gyõr" },
      { value: "windows-1250", name: "Windows-1250", line: "1,Győr" },
    ];
    const textReading = { delimiter: ",", delimiterSource: "default", encoding: "Windows-1252", encodingSource: "detected" } as const;
    show("hu.csv", fileInfo({ format: "csv", family: "tabular", textReading: { ...textReading, encodingChoices } }), applyDialect);
    fireEvent.click(screen.getByRole("button", { name: /Windows-1252 or Windows-1250/ }));

    expect(screen.getAllByText("1,Gyõr")[0]).toBeTruthy();
    expect(screen.getAllByText("1,Győr")[0]).toBeTruthy();
    const pick = screen.getAllByRole("button", { name: "Read as Windows-1250" })[0];
    expect(document.getElementById(pick.getAttribute("aria-describedby")!)?.textContent).toBe("1,Győr");
    fireEvent.click(pick);
    expect(applyDialect).toHaveBeenCalledExactlyOnceWith({ ...NO_DIALECT, encoding: "windows-1250" });
  });
});
