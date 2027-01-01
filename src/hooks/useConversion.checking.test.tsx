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

import {
  COMMAND_CANCEL_CONVERSION,
  COMMAND_CONVERT_FILE,
  COMMAND_INSPECT_FILE,
  EVENT_CONVERT_PROGRESS,
  type ConvertOutcome,
  type ProgressPayload,
} from "../ipc.generated";
import { inspection } from "../testing/inspection";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";

const outcome: ConvertOutcome = { rows: 9, inputBytes: 10, outputBytes: 5, outputPath: "/d/orders.parquet", durationMs: 12 };
const mismatch = { kind: "verify-mismatch", message: "", fields: { path: "/d/orders.csv", publishedPath: "/d/orders.parquet" } };

let answer: { written: (outcome: ConvertOutcome) => void; refused: (error: unknown) => void };

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.listeners.clear();
  mocks.invoke.mockImplementation((command: string) => {
    if (command === COMMAND_INSPECT_FILE) return Promise.resolve(inspection({ format: "csv" }));
    if (command === COMMAND_CONVERT_FILE) return new Promise((written, refused) => (answer = { written, refused }));
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

async function converting() {
  const { result } = renderHook(() =>
    useConversion({
      ...CONVERSION_ARGS,
      target: "parquet",
      setTarget: () => {},
      image: { quality: 90, lossless: false, stripMetadata: true },
    }),
  );
  act(() => result.current.openPath("/d/orders.csv"));
  await waitFor(() => expect(result.current.phase.name).toBe("ready"));
  act(() => void result.current.startConvert());
  const { phase } = result.current;
  if (phase.name !== "converting") throw new Error(phase.name);
  const { operationId } = phase;
  const send = (over: Partial<ProgressPayload>) =>
    act(() => mocks.listeners.get(EVENT_CONVERT_PROGRESS)!({ payload: { operationId, rows: 9, percent: null, stage: null, completedPages: null, totalPages: null, ...over } }));
  return { result, send };
}

const cancels = () => mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_CANCEL_CONVERSION);

describe("the read-back of a new file", () => {
  it("follows the last percentage and ends with the finished file", async () => {
    const { result, send } = await converting();
    send({ percent: 97 });
    expect(result.current.phase).toMatchObject({ name: "converting", to: "parquet", percent: 97, stage: null });
    send({ stage: "checking" });
    expect(result.current.phase).toMatchObject({ name: "converting", percent: null, stage: "checking" });
    await act(async () => answer.written(outcome));
    expect(result.current.phase).toMatchObject({ name: "done", outcome });
    expect(result.current.error).toBeNull();
  });

  it("does not come back when its events arrive after the answer", async () => {
    const { result, send } = await converting();
    await act(async () => answer.written(outcome));
    const finished = result.current.phase;
    send({ percent: 97 });
    send({ stage: "checking" });
    expect(finished.name).toBe("done");
    expect(result.current.phase).toBe(finished);
  });

  it("gives the failure and the file that was kept when it finds a difference", async () => {
    const { result, send } = await converting();
    send({ stage: "checking" });
    await act(async () => answer.refused(mismatch));
    expect(result.current.phase).toMatchObject({ name: "ready", path: "/d/orders.csv", lastOutcome: "failed" });
    expect(result.current.error).toMatchObject({ kind: "verify-mismatch", fields: { publishedPath: "/d/orders.parquet" } });
    send({ stage: "checking" });
    expect(result.current.phase.name).toBe("ready");
  });

  it("goes on to the finished file when Cancel came too late to stop it", async () => {
    const { result, send } = await converting();
    await act(async () => result.current.cancelConversion());
    send({ stage: "checking" });
    expect(result.current.phase).toMatchObject({ name: "converting", stage: "checking", cancelRequested: true });
    await act(async () => answer.written(outcome));
    expect(result.current.phase.name).toBe("done");
    expect(cancels()).toHaveLength(1);
  });

  it("does not begin in a run that was cancelled in time", async () => {
    const { result, send } = await converting();
    await act(async () => result.current.cancelConversion());
    await act(async () => answer.refused({ kind: "cancelled", message: "", fields: {} }));
    expect(result.current.phase).toMatchObject({ name: "ready", lastOutcome: "stopped" });
    send({ percent: 97 });
    expect(result.current.phase.name).toBe("ready");
  });

  it("cannot be cancelled", async () => {
    const { result, send } = await converting();
    send({ stage: "checking" });
    await act(async () => result.current.cancelConversion());
    expect(result.current.phase).toMatchObject({ stage: "checking", cancelRequested: false });
    expect(cancels()).toEqual([]);
  });
});
