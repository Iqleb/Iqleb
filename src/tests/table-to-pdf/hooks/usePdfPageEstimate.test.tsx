import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { usePdfPageEstimate } from "../../../hooks/usePdfPageEstimate";
import { COMMAND_ESTIMATE_PDF_PAGES } from "../../../ipc.generated";
import { PDF_DEFAULTS } from "../fixtures";

const request = { path: "C:/data/book.xlsx", sheet: "Beta", allSheets: false, pdf: PDF_DEFAULTS };
const settle = () => act(async () => void (await vi.advanceTimersByTimeAsync(300)));

beforeEach(() => {
  vi.useFakeTimers();
  mocks.invoke.mockReset();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("usePdfPageEstimate", () => {
  it("asks for the pages after the options settle and reports them", async () => {
    mocks.invoke.mockResolvedValue({ pages: 7, maxPages: 5000 });
    const { result } = renderHook(() => usePdfPageEstimate(request));
    expect(result.current).toEqual({ status: "pending" });
    expect(mocks.invoke).not.toHaveBeenCalled();
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_ESTIMATE_PDF_PAGES, {
      input: "C:/data/book.xlsx",
      sheet: "Beta",
      pdf: {
        pageSize: "original",
        marginMm: 0,
        orientation: "auto",
        repeatHeader: true,
        allFrames: false,
        allSheets: false,
      },
    });
    expect(result.current).toEqual({ status: "ready", pages: 7, maxPages: 5000 });
  });

  it("estimates every sheet in one PDF when all sheets are chosen", async () => {
    mocks.invoke.mockResolvedValue({ pages: 9, maxPages: 5000 });
    renderHook(() => usePdfPageEstimate({ ...request, sheet: null, allSheets: true }));
    await settle();
    expect(mocks.invoke.mock.calls[0][1]).toMatchObject({ pdf: { allSheets: true } });
  });

  it("reports the refusal with its kind", async () => {
    mocks.invoke.mockRejectedValue({ kind: "write-failed", message: "too many", fields: {} });
    const { result } = renderHook(() => usePdfPageEstimate(request));
    await settle();
    expect(result.current).toEqual({
      status: "refused",
      error: { kind: "write-failed", message: "too many", fields: {} },
    });
  });

  it("drops an answer that arrives after the options changed", async () => {
    let first: (value: unknown) => void = () => {};
    mocks.invoke
      .mockImplementationOnce(() => new Promise((resolve) => (first = resolve)))
      .mockResolvedValueOnce({ pages: 3, maxPages: 5000 });
    const { result, rerender } = renderHook(({ pdf }) => usePdfPageEstimate({ ...request, pdf }), {
      initialProps: { pdf: PDF_DEFAULTS },
    });
    await settle();
    rerender({ pdf: { ...PDF_DEFAULTS, orientation: "landscape" } });
    await settle();
    await act(async () => first({ pages: 99, maxPages: 5000 }));
    expect(result.current).toEqual({ status: "ready", pages: 3, maxPages: 5000 });
  });

  it("does nothing without a request", () => {
    const { result } = renderHook(() => usePdfPageEstimate(null));
    expect(result.current).toBeNull();
    expect(mocks.invoke).not.toHaveBeenCalled();
  });
});
