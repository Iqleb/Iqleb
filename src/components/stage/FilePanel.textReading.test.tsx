import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import type { DesktopInspection } from "../../ipc.generated";
import { inShell, openAllSettings } from "../../testing/settingsTab";
import { filePanel } from "../../testing/stagePanels";
import { inspection } from "../../testing/inspection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

afterEach(cleanup);

const STATS = { nullCount: 0, min: null, max: null, distinct: 2, distinctExact: true };

const info: DesktopInspection = inspection({
  columns: [
    { name: "name", type: "string", arrowType: "Utf8", stats: STATS },
    { name: "price", type: "integer", arrowType: "Int64", stats: STATS },
  ],
  rowCount: 2,
  sample: [
    ["Tea", "3"],
    ["Cake", "5"],
  ],
  suggestedDelimiter: ";",
  statsScope: { source: "scan", rows: 2, complete: true },
  fileBytes: 26,
  textReading: { delimiter: ";", delimiterSource: "detected", encoding: "UTF-8", encodingSource: "default" },
});

describe("FilePanel text reading", () => {
  it("shows a semicolon .csv in columns and names the semicolon as detected in Text options", () => {
    render(
      inShell(
        filePanel({ name: "ready", path: "prices.csv", info, sheet: null }),
      ),
    );
    openAllSettings();

    expect(screen.getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual(
      expect.arrayContaining([expect.stringContaining("name"), expect.stringContaining("price")]),
    );
    expect(screen.getByText("In use: semicolons (detected)")).toBeTruthy();
    expect(screen.getByText("In use: UTF-8 (the default)")).toBeTruthy();
    expect(screen.getAllByText("Read with semicolons as the separator")[0]).toBeTruthy();
  });
});
