import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_ESTIMATE_PDF_PAGES } from "../ipc.generated";
import { DEFAULT_PDF_OPTIONS, pdfArgs } from "../state";
import { usePdfPageEstimate, type PdfPageEstimateRequest } from "./usePdfPageEstimate";
import { deferred } from "../testing/deferred";

const request: PdfPageEstimateRequest = { path: "/d/a.xlsx", sheet: "Sheet1", allSheets: true, pdf: DEFAULT_PDF_OPTIONS };
const other = { ...request, path: "/d/b.xlsx" };

const render = (initial: PdfPageEstimateRequest | null = request) =>
  renderHook((props: PdfPageEstimateRequest | null) => usePdfPageEstimate(props), { initialProps: initial });

const wait = (ms = 300) => act(() => vi.advanceTimersByTimeAsync(ms));

beforeEach(() => {
  vi.useFakeTimers();
  mocks.invoke.mockReset().mockResolvedValue({ pages: 3, maxPages: 500 });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("usePdfPageEstimate", () => {
  it("is nothing and asks nothing without a request", async () => {
    const { result } = render(null);
    await wait();
    expect(result.current).toBeNull();
    expect(mocks.invoke).not.toHaveBeenCalled();
  });

  it("is pending, then asks after the pause and reports the pages", async () => {
    const { result } = render();
    expect(result.current).toEqual({ status: "pending" });
    await wait(299);
    expect(mocks.invoke).not.toHaveBeenCalled();
    await wait(1);
    expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith(COMMAND_ESTIMATE_PDF_PAGES, {
      input: "/d/a.xlsx",
      sheet: "Sheet1",
      pdf: pdfArgs(DEFAULT_PDF_OPTIONS, false, true),
    });
    expect(result.current).toEqual({ status: "ready", pages: 3, maxPages: 500 });
  });

  it("reports a refusal", async () => {
    mocks.invoke.mockRejectedValue({ kind: "io", message: "gone", fields: { path: "/d/a.xlsx" } });
    const { result } = render();
    await wait();
    expect(result.current).toEqual({ status: "refused", error: { kind: "io", message: "gone", fields: { path: "/d/a.xlsx" } } });
  });

  it("asks only for the last of rapid changes", async () => {
    const view = render();
    await wait(200);
    view.rerender(other);
    await wait(299);
    expect(mocks.invoke).not.toHaveBeenCalled();
    await wait(1);
    expect(mocks.invoke).toHaveBeenCalledOnce();
    expect(mocks.invoke.mock.calls[0][1].input).toBe("/d/b.xlsx");
  });

  it.each(["resolve", "reject"] as const)("ignores a replaced request that later settles by %s", async (settle) => {
    const first = deferred();
    mocks.invoke.mockReturnValueOnce(first.promise);
    const view = render();
    await wait();
    view.rerender(other);
    await wait();
    await act(async () => first[settle]({ pages: 99, maxPages: 1 }));
    expect(view.result.current).toEqual({ status: "ready", pages: 3, maxPages: 500 });
  });

  it("goes quiet when the request goes away", async () => {
    const view = render();
    await wait();
    view.rerender(null);
    expect(view.result.current).toBeNull();
  });

  it("never asks after an unmount inside the pause", async () => {
    render().unmount();
    expect(vi.getTimerCount()).toBe(0);
    await wait();
    expect(mocks.invoke).not.toHaveBeenCalled();
  });
});
