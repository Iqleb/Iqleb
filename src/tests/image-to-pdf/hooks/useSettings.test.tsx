import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { useSettings } from "../../../hooks/useSettings";
import { COMMAND_LOAD_SETTINGS } from "../../../ipc.generated";

function loadSettings(saved: Record<string, unknown>) {
  mocks.invoke.mockImplementation((command: string) =>
    Promise.resolve(command === COMMAND_LOAD_SETTINGS ? saved : undefined),
  );
  return renderHook(() => useSettings()).result;
}

beforeEach(() => {
  mocks.invoke.mockReset();
  window.localStorage.clear();
});

afterEach(cleanup);

describe("useSettings PDF page options", () => {
  it("restores a saved page size and clamps the margin", async () => {
    const result = loadSettings({ pdfPageSize: "a4", pdfMarginMm: 400 });
    await waitFor(() => expect(result.current.pdf).toEqual({ pageSize: "a4", marginMm: 50, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const }));
  });

  it("falls back to the original size for an unknown saved page size", async () => {
    const result = loadSettings({ pdfPageSize: "tabloid", pdfMarginMm: 7 });
    await waitFor(() => expect(result.current.pdf).toEqual({ pageSize: "original", marginMm: 7, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const }));
  });
});
