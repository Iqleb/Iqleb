import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_PLAN_PDF_PAGES } from "../ipc.generated";
import { DEFAULT_PDF_OPTIONS, pdfArgs } from "../state";
import { PAGE_PLAN_DEBOUNCE_MS, usePdfPagePlan, type PdfPagePlanRequest } from "./usePdfPagePlan";
import { deferred } from "../testing/deferred";

const plan = { pages: [] };
const request: PdfPagePlanRequest = { path: "/d/a.png", pdf: DEFAULT_PDF_OPTIONS, allFrames: true };
const other = { ...request, path: "/d/b.png" };

const render = (initial: PdfPagePlanRequest | null = request) =>
  renderHook((props: PdfPagePlanRequest | null) => usePdfPagePlan(props), { initialProps: initial });

const wait = (ms = PAGE_PLAN_DEBOUNCE_MS) => act(() => vi.advanceTimersByTimeAsync(ms));

beforeEach(() => {
  vi.useFakeTimers();
  mocks.invoke.mockReset().mockResolvedValue(plan);
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("usePdfPagePlan", () => {
  it("is nothing and asks nothing without a request", async () => {
    const { result } = render(null);
    await wait();
    expect(result.current).toBeNull();
    expect(mocks.invoke).not.toHaveBeenCalled();
  });

  it("asks after the pause and keeps what the plan was made for", async () => {
    const { result } = render({ ...request, pdf: { ...DEFAULT_PDF_OPTIONS, pageSize: "a4", marginMm: 10 } });
    expect(result.current).toBeNull();
    await wait(PAGE_PLAN_DEBOUNCE_MS - 1);
    expect(mocks.invoke).not.toHaveBeenCalled();
    await wait(1);
    expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith(COMMAND_PLAN_PDF_PAGES, {
      input: "/d/a.png",
      pdf: pdfArgs({ ...DEFAULT_PDF_OPTIONS, pageSize: "a4", marginMm: 10 }, true),
    });
    expect(result.current).toEqual({ status: "ready", path: "/d/a.png", plan, marginMm: 10, original: false });
  });

  it("does not ask again for an equal request or for options that leave the pages alone", async () => {
    const view = render();
    await wait();
    view.rerender({ ...request, pdf: { ...DEFAULT_PDF_OPTIONS, repeatHeader: false } });
    await wait();
    expect(mocks.invoke).toHaveBeenCalledOnce();
    expect(view.result.current).toMatchObject({ status: "ready", original: true });
  });

  it("reports a refusal for its own file", async () => {
    mocks.invoke.mockRejectedValue("broken");
    const { result } = render();
    await wait();
    expect(result.current).toEqual({
      status: "refused",
      path: "/d/a.png",
      error: { kind: "internal", message: "broken", fields: {} },
    });
  });

  it("never shows one file's plan under another", async () => {
    const view = render();
    await wait();
    view.rerender(other);
    expect(view.result.current).toBeNull();
    await wait();
    expect(view.result.current).toMatchObject({ path: "/d/b.png" });
  });

  it.each(["resolve", "reject"] as const)("ignores a replaced request that later settles by %s", async (settle) => {
    const first = deferred();
    mocks.invoke.mockReturnValueOnce(first.promise);
    const view = render();
    await wait();
    view.rerender(other);
    await wait();
    await act(async () => first[settle](plan));
    expect(view.result.current).toMatchObject({ status: "ready", path: "/d/b.png" });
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
