import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), progress: undefined as undefined | ((event: { payload: unknown }) => void) }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (_: string, handler: (event: { payload: unknown }) => void) => {
    mocks.progress = handler;
    return Promise.resolve(() => {});
  },
}));

import { COMMAND_CANCEL_CONVERSION, COMMAND_PLAN_SPLIT, type SplitPlan } from "../ipc.generated";
import type { SplitRequest } from "../split";
import { deferred } from "../testing/deferred";
import { useSplitPlan } from "./useSplitPlan";

const request: SplitRequest = { input: "/d/a.csv", split: { by: "column", column: "city" } };
const other: SplitRequest = { ...request, split: { by: "column", column: "year" } };
const plan: SplitPlan = { rows: 3, values: 1, sheetLimit: 200, tooManySheets: false, sheets: [{ name: "Oslo", rows: 3, followOn: false }] };

const render = (initial: SplitRequest | null) => renderHook((props: SplitRequest | null) => useSplitPlan(props), { initialProps: initial });
const wait = (ms = 300) => act(() => vi.advanceTimersByTimeAsync(ms));
const calls = (command: string) => mocks.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

beforeEach(() => {
  vi.useFakeTimers();
  mocks.invoke.mockReset().mockResolvedValue(plan);
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

it("asks nothing without a request", async () => {
  const { result } = render(null);
  await wait();
  expect(result.current).toBeNull();
  expect(mocks.invoke).not.toHaveBeenCalled();
});

it("counts after a pause, says how far it is, and gives the plan", async () => {
  const pending = deferred<SplitPlan>();
  mocks.invoke.mockReturnValueOnce(pending.promise);
  const { result } = render(request);
  await wait(299);
  expect(mocks.invoke).not.toHaveBeenCalled();
  await wait(1);
  const [{ operationId, ...sent }] = calls(COMMAND_PLAN_SPLIT);
  expect(sent).toEqual(request);
  act(() => mocks.progress!({ payload: { operationId: "another", rows: 9, percent: 90 } }));
  expect(result.current).toMatchObject({ status: "counting", rows: 0 });
  act(() => mocks.progress!({ payload: { operationId, rows: 2, percent: 60 } }));
  expect(result.current).toMatchObject({ status: "counting", rows: 2, percent: 60 });
  await act(async () => pending.resolve(plan));
  act(() => mocks.progress!({ payload: { operationId, rows: 3, percent: 100 } }));
  expect(result.current).toEqual({ status: "ready", plan });
});

it("stops the count of a replaced request and ignores its late answer", async () => {
  const pending = deferred<SplitPlan>();
  mocks.invoke.mockReturnValueOnce(pending.promise);
  const view = render(request);
  await wait();
  const [{ operationId }] = calls(COMMAND_PLAN_SPLIT);
  view.rerender(other);
  expect(calls(COMMAND_CANCEL_CONVERSION)).toEqual([{ operationId }]);
  expect(view.result.current).toMatchObject({ status: "counting", rows: 0 });
  await wait();
  await act(async () => pending.resolve({ ...plan, rows: 99 }));
  expect(view.result.current).toEqual({ status: "ready", plan });
});

it.each([
  ["a plan", () => Promise.resolve(plan)],
  ["a refusal", () => Promise.reject({ kind: "read-failed", message: "gone", fields: {} })],
])("counts the same request again after %s was put away", async (_, answer) => {
  mocks.invoke.mockImplementation(answer);
  const view = render(request);
  await wait();
  view.rerender(null);
  view.rerender(request);
  expect(view.result.current).toMatchObject({ status: "counting" });
  await wait();
  expect(calls(COMMAND_PLAN_SPLIT)).toHaveLength(2);
});

it("gives a refusal, and cancels nothing once the count has ended", async () => {
  const error = { kind: "read-failed", message: "gone", fields: {} };
  mocks.invoke.mockRejectedValue(error);
  const view = render(request);
  await wait();
  expect(view.result.current).toEqual({ status: "refused", error });
  view.unmount();
  expect(calls(COMMAND_CANCEL_CONVERSION)).toEqual([]);
});
