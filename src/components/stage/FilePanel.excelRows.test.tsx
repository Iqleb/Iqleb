import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { XLSX_MAX_DATA_ROWS } from "../../messages";
import type { Routes } from "../../targets";
import { inspection } from "../../testing/inspection";
import { inShell } from "../../testing/settingsTab";
import { PHASES, filePanel } from "../../testing/stagePanels";

const long = inspection({ format: "parquet", rowCount: XLSX_MAX_DATA_ROWS + 1 });

function reason(name: "ready" | "converting", routes: Routes) {
  render(inShell(filePanel({ ...PHASES[name], info: long }, {}, { target: "csv", routes })));
  fireEvent.click(screen.getByRole("button", { name: "Inspect" }));
  fireEvent.click(screen.getByRole("tab", { name: /changes/i }));
  return screen.queryAllByText("Too many rows for Excel").length > 0;
}

afterEach(cleanup);

describe("CSV for a file with more rows than Excel holds", () => {
  it.each(["ready", "converting"] as const)("gives the reason while %s", (name) => {
    expect(reason(name, {})).toBe(true);
  });

  it.each(["ready", "converting"] as const)("gives no reason while %s when CSV was remembered", (name) => {
    expect(reason(name, { parquet: { to: "csv", updatedAt: 1 } })).toBe(false);
  });
});
