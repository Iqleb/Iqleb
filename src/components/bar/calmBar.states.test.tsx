import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { ZSTD_DEFAULT_LEVEL } from "../../formats";
import type { ConvertOutcome, DesktopInspection, Diagnostic } from "../../ipc.generated";
import { defaults, inspection, picture } from "../../testing/inspection";
import { filePanel } from "../../testing/stagePanels";

const csv = inspection({
  columns: [{ name: "id", type: "integer", stats: { nullCount: 0, min: "1", max: "2", distinct: 2, distinctExact: true } }],
  rowCount: 2,
  sample: [["1"], ["2"]],
  fileBytes: 900_000_000,
});
const tiff = inspection({ format: "tiff", family: "image", image: picture, fileBytes: 900_000_000 });

const scannedPage: Diagnostic = {
  code: "unsupported-content",
  severity: "warning",
  location: { packagePart: null, page: 4, slide: null, object: null },
  construct: "page",
  action: "rasterized",
  fidelityImpact: "non-editable-fallback",
  message: "The page is a scanned image.",
};
const pdf = inspection({
  format: "pdf",
  family: "document",
  pdf: { pages: 9, positionedText: 4, tables: 0, images: 1, imageFallbackPages: 1, textPreview: "Text.", diagnostics: [scannedPage] },
});
const outcome: ConvertOutcome = { rows: 0, inputBytes: 10, outputBytes: 5, outputPath: "C:/data/report.docx", durationMs: 1 };

function show(info: DesktopInspection, target: string, over: Parameters<typeof filePanel>[2] = {}, phase?: Parameters<typeof filePanel>[0]) {
  const values = defaults();
  render(
    filePanel(phase ?? { name: "ready", path: `C:/data/orders.${info.format}`, info, sheet: null }, {}, {
      target,
      codec: values.codec,
      image: values.image,
      pdf: values.pdf,
      dialect: values.dialect,
      savePreset: () => ({ id: "p1" }),
      ...over,
    }),
  );
  return screen.getByRole("group", { name: "Conversion" });
}

const controls = (bar: HTMLElement) =>
  Array.from(bar.querySelectorAll(".targetlist__button, .planline, .bar__estimate, button.primary"), (control) =>
    control.matches(".bar__estimate") ? "estimate" : control.getAttribute("aria-label") ?? control.textContent,
  );

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("calm bar, drawn states", () => {
  it("1: at rest holds Convert to, the plan line, the estimate and Convert, in that order", () => {
    const bar = show(csv, "parquet");
    expect(controls(bar)).toEqual([
      "Convert to: Parquet. Choose target",
      "Settings: snappy compression, next to the original. Change them",
      "estimate",
      "Convert",
    ]);
    expect(bar.querySelectorAll(".bar__row")).toHaveLength(1);
    expect(bar.querySelector(".planline__part[data-set]")).toBeNull();
    expect(within(bar).getByRole("button", { name: "Convert" }).hasAttribute("aria-disabled")).toBe(false);
  });

  it("2: a setting set by hand carries the dot and is named as set by you", () => {
    const bar = show(csv, "parquet", { codec: "zstd" });
    expect(within(bar).getByRole("button", { name: "Settings: zstd compression (set by you), next to the original. Change them" })).toBeTruthy();
    expect(Array.from(bar.querySelectorAll(".planline__part[data-set]"), (part) => part.textContent)).toEqual(["zstd compression"]);
  });

  it("2: two settings, one set by hand", () => {
    const bar = show(tiff, "pdf", { pdf: { ...defaults().pdf, pageSize: "a4" } });
    expect(within(bar).getByRole("button", { name: "Settings: A4 (set by you), no margin, next to the original. Change them" })).toBeTruthy();
  });

  it("4: a long plan line is cut by whole parts and keeps its name", () => {
    vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(40);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(20);
    const bar = show(tiff, "pdf", { pdf: { ...defaults().pdf, pageSize: "a4" } });
    const line = within(bar).getByRole("button", { name: /^Settings: A4 \(set by you\), no margin/ });
    expect(line.hasAttribute("data-cut")).toBe(true);
    expect(Array.from(line.querySelectorAll(".planline__part"), (part) => part.textContent)).toEqual([
      "A4",
      "No margin",
      "Next to the original",
    ]);
  });

  it("5: without an estimate the other three keep their order", () => {
    const bar = show({ ...csv, fileBytes: null }, "parquet");
    expect(controls(bar)).toEqual([
      "Convert to: Parquet. Choose target",
      "Settings: snappy compression, next to the original. Change them",
      "Convert",
    ]);
  });

  it("6: with no target chosen, the list asks for one and Convert waits for it", () => {
    const bar = show(csv, "");
    expect(controls(bar)).toEqual(["Convert to: not chosen. Choose a format", "Convert"]);
    const convert = within(bar).getByRole("button", { name: "Convert" });
    expect(convert.getAttribute("aria-disabled")).toBe("true");
    expect(convert.getAttribute("aria-description")).toBe("Choose a format first");
    expect(convert.hasAttribute("data-focus")).toBe(false);
    expect(bar.querySelector(".targetlist__button")?.getAttribute("data-focus")).toBe("file");
  });

  it("7: while the first rows are read, Convert waits for them", () => {
    const bar = show(csv, "parquet", { rereading: true });
    const convert = within(bar).getByRole("button", { name: "Convert" });
    expect(convert.getAttribute("aria-disabled")).toBe("true");
    expect(convert.getAttribute("aria-description")).toBe("Waiting for the first rows");
  });

  it("a fixed route says what is written and opens settings with nothing to choose", () => {
    const bar = show(inspection({ format: "jpeg", family: "image", image: picture }), "ico");
    const line = within(bar).getByRole("button", { name: "Saved next to the original. Change the settings" });
    fireEvent.click(line);
    expect(within(bar).getByRole("dialog", { name: /^Settings for \w+ to ICO$/ })).toBeTruthy();
  });

  it("opens the route's settings from the plan line and closes them on Escape", () => {
    const bar = show(csv, "parquet", { codec: "zstd", zstdLevel: String(ZSTD_DEFAULT_LEVEL) });
    const line = bar.querySelector<HTMLElement>(".planline")!;
    fireEvent.click(line);
    const dialog = within(bar).getByRole("dialog", { name: "Settings for CSV to Parquet" });
    expect(line.getAttribute("aria-expanded")).toBe("true");
    expect(Array.from(dialog.querySelectorAll("[data-setting]"), (row) => row.getAttribute("data-setting"))).toEqual([
      "encoding",
      "separator",
      "firstLine",
      "codec",
    ]);
    fireEvent.keyDown(dialog, { key: "Escape" });
    expect(within(bar).queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(line);
  });

  it("closes the settings on Escape while focus is outside them", () => {
    const bar = show(csv, "parquet", { codec: "zstd" });
    const line = bar.querySelector<HTMLElement>(".planline")!;
    fireEvent.click(line);
    (document.activeElement as HTMLElement).blur();
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(within(bar).queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(line);
  });

  it("closes the settings on a press elsewhere and leaves focus where it is", () => {
    const bar = show(csv, "parquet", { codec: "zstd" });
    const line = bar.querySelector<HTMLElement>(".planline")!;
    fireEvent.click(line);
    fireEvent.pointerDown(within(bar).getByRole("dialog"));
    expect(within(bar).getByRole("dialog")).toBeTruthy();
    fireEvent.pointerDown(document.body);
    expect(within(bar).queryByRole("dialog")).toBeNull();
    expect(document.activeElement).not.toBe(line);
  });

  it("leaves the save shortcut alone while a modal dialog is open or the key was already handled", () => {
    const bar = show(csv, "parquet", { codec: "zstd" });
    const modal = document.body.appendChild(document.createElement("dialog"));
    modal.setAttribute("open", "");
    fireEvent.keyDown(window, { key: "s", code: "KeyS", ctrlKey: true });
    modal.remove();
    expect(within(bar).queryByRole("dialog")).toBeNull();
    const handled = (e: Event) => e.preventDefault();
    document.addEventListener("keydown", handled);
    fireEvent.keyDown(document.body, { key: "s", code: "KeyS", ctrlKey: true });
    document.removeEventListener("keydown", handled);
    expect(within(bar).queryByRole("dialog")).toBeNull();
    fireEvent.keyDown(window, { key: "s", code: "KeyS", ctrlKey: true });
    expect(within(bar).getByRole("dialog")).toBeTruthy();
  });

  it("opens the settings on the preset name from the save shortcut, only when a setting is set by hand", () => {
    const bar = show(csv, "parquet");
    fireEvent.keyDown(window, { key: "s", code: "KeyS", ctrlKey: true });
    expect(within(bar).queryByRole("dialog")).toBeNull();
    cleanup();
    const again = show(csv, "parquet", { codec: "zstd" });
    fireEvent.keyDown(window, { key: "s", code: "KeyS", ctrlKey: true });
    expect(document.activeElement).toBe(within(again).getByRole("textbox", { name: "Preset name" }));
  });

  it("offers no preset while only the camera data setting is set by hand, which a preset leaves alone", () => {
    const bar = show(pdf, "docx", { image: { ...defaults().image, stripMetadata: false } });
    fireEvent.keyDown(window, { key: "s", code: "KeyS", ctrlKey: true });
    expect(within(bar).queryByRole("dialog")).toBeNull();
    fireEvent.click(bar.querySelector<HTMLElement>(".planline")!);
    expect(within(bar).getByRole("button", { name: "Reset" })).toBeTruthy();
    const save = within(bar).getByRole("button", { name: "Save as preset" });
    expect(save.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(save);
    expect(within(bar).queryByRole("textbox")).toBeNull();
  });
});

describe("calm bar, notices", () => {
  it("draws no boxed notices above the bar and keeps each one in the token", () => {
    const bar = show(pdf, "docx");
    expect(bar.querySelectorAll(".bar__row")).toHaveLength(1);
    expect(within(bar).queryByRole("note")).toBeNull();
    expect(document.querySelector(".notice, .notices")).toBeNull();
    fireEvent.click(within(bar).getByRole("button", { name: /^Before you convert: .+, 1 more$/ }));
    const dialog = within(bar).getByRole("dialog");
    expect(Array.from(dialog.querySelectorAll("b"), (title) => title.textContent)).toEqual([
      "Warning: Page 4 stays a picture",
      "Word output is editable, not identical",
    ]);
    cleanup();

    const data = show({ ...csv, suggestedDelimiter: ";" }, "parquet");
    expect(document.querySelector(".notice, .notices")).toBeNull();
    fireEvent.click(within(data).getByRole("button", { name: /^Before you convert/ }));
    expect(within(data).getByRole("button", { name: "Read it with commas" })).toBeTruthy();
  });

  it("hides the token when there is nothing to say", () => {
    const bar = show(inspection({ rowCount: 2 }), "parquet");
    expect(bar.querySelector("[data-count]")).toBeNull();
  });

  it("repeats the loss on the done face as one past-tense line, with no boxes", () => {
    const bar = show(pdf, "docx", {}, { name: "done", path: "C:/data/report.pdf", info: pdf, to: "docx", outcome, readBack: null });
    expect(document.querySelector(".notice, .notices")).toBeNull();
    const line = within(bar).getByRole("note", { name: "What changed" });
    expect(line.textContent).toBe("Changed: Page 4 was written as a pictureScanned: its text can’t be edited or searched.");
    expect(within(line).queryByRole("button")).toBeNull();
    expect(line.compareDocumentPosition(bar.querySelector(".bar__state")!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("keeps the notices on the failed bar, beside Try again", () => {
    const bar = show(pdf, "docx", { error: { kind: "write-failed", message: "disk full", fields: {} } });
    expect(within(bar).getByRole("button", { name: "Try again" })).toBeTruthy();
    fireEvent.click(within(bar).getByRole("button", { name: "Before you convert: Page 4 stays a picture, 1 more" }));
    expect(within(bar).getByRole("dialog").querySelector("b")?.textContent).toBe("Warning: Page 4 stays a picture");
  });
});
