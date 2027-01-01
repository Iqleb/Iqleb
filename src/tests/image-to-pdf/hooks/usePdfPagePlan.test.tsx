import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { PAGE_PLAN_DEBOUNCE_MS, usePdfPagePlan, type PdfPagePlanRequest } from "../../../hooks/usePdfPagePlan";
import { COMMAND_PLAN_PDF_PAGES, type PdfPagePlan } from "../../../ipc.generated";
import { PDF_DEFAULTS } from "../fixtures";
import { FOUR_PAGES } from "../pagePlans";

const answers: { resolve: (plan: PdfPagePlan) => void; reject: (error: unknown) => void }[] = [];
const request = (over: Partial<PdfPagePlanRequest["pdf"]> = {}, path = "/d/scan.tiff"): PdfPagePlanRequest => ({
  path,
  pdf: { ...PDF_DEFAULTS, pageSize: "a4", ...over },
  allFrames: true,
});
const tick = (ms = PAGE_PLAN_DEBOUNCE_MS) => act(async () => vi.advanceTimersByTime(ms));
const answer = (index: number, plan: PdfPagePlan = FOUR_PAGES) => act(async () => answers[index].resolve(plan));

beforeEach(() => {
  vi.useFakeTimers();
  answers.length = 0;
  invoke.mockReset();
  invoke.mockImplementation(() => new Promise((resolve, reject) => answers.push({ resolve, reject })));
});
afterEach(() => vi.useRealTimers());

describe("the page plan of a picture going to PDF", () => {
  it("asks the engine once, after the pause, with the page size, margin and frames of the conversion", async () => {
    const hook = renderHook(({ req }) => usePdfPagePlan(req), { initialProps: { req: request({ marginMm: 20 }) } });
    expect(invoke).not.toHaveBeenCalled();
    expect(hook.result.current).toBeNull();
    await tick();
    expect(invoke.mock.calls).toEqual([
      [COMMAND_PLAN_PDF_PAGES, { input: "/d/scan.tiff", pdf: expect.objectContaining({ pageSize: "a4", marginMm: 20, allFrames: true }) }],
    ]);
    await answer(0);
    expect(hook.result.current).toEqual({ status: "ready", path: "/d/scan.tiff", plan: FOUR_PAGES, marginMm: 20, original: false });
  });

  it("says the plan was made for the page size Original", async () => {
    const hook = renderHook(({ req }) => usePdfPagePlan(req), { initialProps: { req: request({ pageSize: "original" }) } });
    await tick();
    await answer(0);
    expect(hook.result.current).toMatchObject({ status: "ready", original: true });
  });

  it("asks once more for a changed margin and keeps the pages it had until the answer", async () => {
    const hook = renderHook(({ req }) => usePdfPagePlan(req), { initialProps: { req: request() } });
    await tick();
    await answer(0);
    hook.rerender({ req: request({ marginMm: 5 }) });
    hook.rerender({ req: request({ marginMm: 12 }) });
    hook.rerender({ req: request({ marginMm: 20 }) });
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(hook.result.current).toMatchObject({ status: "ready", marginMm: 0 });
    await tick(PAGE_PLAN_DEBOUNCE_MS - 1);
    expect(invoke).toHaveBeenCalledTimes(1);
    await tick(1);
    expect(invoke).toHaveBeenCalledTimes(2);
    expect(hook.result.current).toMatchObject({ status: "ready", marginMm: 0 });
    const moved = { ...FOUR_PAGES, totalPages: 9 };
    await answer(1, moved);
    expect(hook.result.current).toEqual({ status: "ready", path: "/d/scan.tiff", plan: moved, marginMm: 20, original: false });
  });

  it("does not ask again for a setting the page plan does not depend on", async () => {
    const hook = renderHook(({ req }) => usePdfPagePlan(req), { initialProps: { req: request() } });
    await tick();
    hook.rerender({ req: request({ repeatHeader: false, sheets: "separate" }) });
    await tick();
    expect(invoke).toHaveBeenCalledTimes(1);
  });

  it("drops an answer that arrives after the settings moved on", async () => {
    const hook = renderHook(({ req }) => usePdfPagePlan(req), { initialProps: { req: request() } });
    await tick();
    hook.rerender({ req: request({ marginMm: 20 }) });
    await answer(0);
    expect(hook.result.current).toBeNull();
    await tick();
    await answer(1);
    expect(hook.result.current).toMatchObject({ marginMm: 20 });
  });

  it("hands on the engine's refusal as it was given", async () => {
    const hook = renderHook(({ req }) => usePdfPagePlan(req), { initialProps: { req: request() } });
    await tick();
    await act(async () => answers[0].reject({ kind: "read-failed", message: "bad frame", fields: {} }));
    expect(hook.result.current).toEqual({ status: "refused", path: "/d/scan.tiff", error: { kind: "read-failed", message: "bad frame", fields: {} } });
  });

  it("shows nothing of one file for another, and asks nothing when there is no picture going to PDF", async () => {
    const hook = renderHook(({ req }: { req: PdfPagePlanRequest | null }) => usePdfPagePlan(req), {
      initialProps: { req: request() as PdfPagePlanRequest | null },
    });
    await tick();
    await answer(0);
    hook.rerender({ req: request({}, "/d/other.tiff") });
    expect(hook.result.current).toBeNull();
    hook.rerender({ req: null });
    await tick();
    expect(hook.result.current).toBeNull();
    expect(invoke).toHaveBeenCalledTimes(1);
  });
});
