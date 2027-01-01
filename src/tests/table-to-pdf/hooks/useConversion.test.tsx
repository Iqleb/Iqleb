import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (event: string, handler: (event: { payload: unknown }) => void) => {
    mocks.listeners.set(event, handler);
    return Promise.resolve(() => {});
  },
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { useConversion } from "../../../hooks/useConversion";
import {
  COMMAND_CONVERT_FILE,
  COMMAND_CONVERT_SHEETS,
  COMMAND_INSPECT_FILE,
  EVENT_CONVERT_PROGRESS,
} from "../../../ipc.generated";
import type { PdfOptions } from "../../../state";
import { CONVERSION_ARGS } from "../../../testing/conversionArgs";
import { PDF_DEFAULTS, PRINTED, WORKBOOK } from "../fixtures";

function renderConversion(pdf: PdfOptions) {
  return renderHook(() =>
    useConversion({
      ...CONVERSION_ARGS,
      target: "pdf",
      setTarget: vi.fn(),
      pdf,
    }),
  );
}

function callOf(command: string) {
  return mocks.invoke.mock.calls.find(([name]) => name === command)?.[1];
}

async function openWorkbook(pdf: PdfOptions) {
  mocks.invoke.mockImplementation((command: string) => {
    if (command === COMMAND_INSPECT_FILE) return Promise.resolve(WORKBOOK);
    if (command === COMMAND_CONVERT_SHEETS) return Promise.resolve([]);
    return Promise.resolve(PRINTED);
  });
  const hook = renderConversion(pdf);
  act(() => hook.result.current.openPath("C:/data/book.xlsx"));
  await waitFor(() => expect(hook.result.current.phase.name).toBe("ready"));
  return hook;
}

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.listeners.clear();
});

afterEach(cleanup);

describe("useConversion printing a workbook to PDF", () => {
  it("sends the page options with the chosen sheet", async () => {
    const { result } = await openWorkbook({ ...PDF_DEFAULTS, orientation: "landscape", repeatHeader: false });
    await act(async () => {
      await result.current.startConvert();
    });
    expect(callOf(COMMAND_CONVERT_FILE)).toMatchObject({
      pdf: { orientation: "landscape", repeatHeader: false, allSheets: false },
    });
  });

  it("puts every sheet in one PDF by default", async () => {
    const { result } = await openWorkbook(PDF_DEFAULTS);
    act(() => result.current.setAllSheets(true));
    await act(async () => {
      await result.current.startConvert();
    });
    expect(callOf(COMMAND_CONVERT_SHEETS)).toBeUndefined();
    expect(callOf(COMMAND_CONVERT_FILE)).toMatchObject({ pdf: { allSheets: true } });
    expect(result.current.phase.name).toBe("done");
  });

  it("fans out one PDF per sheet with the page options when asked", async () => {
    const { result } = await openWorkbook({ ...PDF_DEFAULTS, sheets: "separate", pageSize: "a4", marginMm: 12 });
    act(() => result.current.setAllSheets(true));
    await act(async () => {
      await result.current.startConvert();
    });
    expect(callOf(COMMAND_CONVERT_FILE)).toBeUndefined();
    expect(callOf(COMMAND_CONVERT_SHEETS)).toMatchObject({
      to: "pdf",
      pdf: { pageSize: "a4", marginMm: 12, orientation: "auto", repeatHeader: true, allSheets: false },
    });
  });

  it("shows the pages written as the page progress arrives", async () => {
    let finish: (value: unknown) => void = () => {};
    mocks.invoke.mockImplementation((command: string) => {
      if (command === COMMAND_INSPECT_FILE) return Promise.resolve(WORKBOOK);
      return new Promise((resolve) => (finish = resolve));
    });
    const { result } = renderConversion(PDF_DEFAULTS);
    act(() => result.current.openPath("C:/data/book.xlsx"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    let converting: Promise<void> = Promise.resolve();
    act(() => {
      converting = result.current.startConvert();
    });
    await waitFor(() => expect(result.current.phase.name).toBe("converting"));
    const phase = result.current.phase;
    const operationId = phase.name === "converting" ? phase.operationId : "";
    act(() =>
      mocks.listeners.get(EVENT_CONVERT_PROGRESS)?.({
        payload: { operationId, rows: 3, percent: 60, completedPages: 3, totalPages: 5 },
      }),
    );
    const progress = result.current.phase;
    expect(progress.name === "converting" && [progress.completedPages, progress.totalPages, progress.percent]).toEqual([
      3, 5, 60,
    ]);
    await act(async () => {
      finish(PRINTED);
      await converting;
    });
  });
});
