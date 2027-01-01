import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_ESTIMATE_PDF_PAGES } from "../../../ipc.generated";
import { PDF_DEFAULTS, WORKBOOK } from "../fixtures";
import { inShell, openAllSettings } from "../../../testing/settingsTab";
import { filePanel } from "../../../testing/stagePanels";

const READY = { name: "ready", path: "C:/data/book.xlsx", info: WORKBOOK, sheet: "Alpha" } as const;

const show = (over: Parameters<typeof filePanel>[2] = {}, phase: Parameters<typeof filePanel>[0] = READY) => {
  render(inShell(filePanel(phase, {}, { target: "pdf", textOptionsOpen: false, ...over })));
  openAllSettings();
};

const estimate = () => document.querySelector("p.muted[role=status]");

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockResolvedValue({ pages: 4, maxPages: 5000 });
});

afterEach(cleanup);

describe("FilePanel printing a workbook to PDF", () => {
  it("shows the page, orientation and header controls with the counted pages", async () => {
    show();
    expect(screen.getByRole("combobox", { name: "Orientation" })).toBeTruthy();
    expect(screen.getByRole("checkbox", { name: "Repeat the header row on every page" })).toBeTruthy();
    expect(screen.queryByRole("combobox", { name: "Sheets" })).toBeNull();
    await waitFor(() =>
      expect(estimate()?.textContent).toContain("About 4 pages"),
    );
    expect(mocks.invoke).toHaveBeenCalledWith(
      COMMAND_ESTIMATE_PDF_PAGES,
      expect.objectContaining({ input: "C:/data/book.xlsx", sheet: "Alpha" }),
    );
  });

  it("offers the sheet layout when every sheet is chosen and counts them together", async () => {
    show({ allSheets: true });
    expect(screen.getByRole("combobox", { name: "Sheets" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Convert" })).toBeTruthy();
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalled());
    expect(mocks.invoke.mock.calls[0][1]).toMatchObject({ sheet: null, pdf: { allSheets: true } });
  });

  it("converts one file per sheet and skips the estimate in that layout", async () => {
    show({ allSheets: true, pdf: { ...PDF_DEFAULTS, sheets: "separate" } });
    expect(screen.getByRole("button", { name: "Convert 2 sheets" })).toBeTruthy();
    expect(estimate()).toBeNull();
    expect(mocks.invoke).not.toHaveBeenCalled();
  });

  it("asks for no estimate for a source over the size the estimate reads", () => {
    const big = { ...WORKBOOK, fileBytes: 64 * 1024 * 1024 };
    show({}, { ...READY, info: big });
    expect(mocks.invoke).not.toHaveBeenCalled();
    expect(estimate()).toBeNull();
  });

  it("shows nothing for a spreadsheet when the target is not PDF", () => {
    show({ target: "csv" });
    expect(screen.queryByRole("combobox", { name: "Orientation" })).toBeNull();
  });
});
