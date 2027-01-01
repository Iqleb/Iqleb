import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { COMMAND_CONVERT_FILE, COMMAND_INSPECT_FILE, type ConvertOutcome } from "../ipc.generated";
import type { Routes } from "../targets";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { inspection } from "../testing/inspection";
import { useConversion } from "./useConversion";

const outcome: ConvertOutcome = {
  rows: 2,
  inputBytes: 10,
  outputBytes: 5,
  outputPath: "/d/orders.parquet",
  verification: "counts",
  durationMs: 12,
};

let pending: { resolve: (value: ConvertOutcome) => void; reject: (reason: unknown) => void }[] = [];
const onRoute = vi.fn();

beforeEach(() => {
  pending = [];
  onRoute.mockReset();
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string) => {
    if (command === COMMAND_INSPECT_FILE) return Promise.resolve(inspection());
    if (command === COMMAND_CONVERT_FILE)
      return new Promise<ConvertOutcome>((resolve, reject) => pending.push({ resolve, reject }));
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

async function converting(routes?: Routes) {
  const view = renderHook(
    ({ target }) =>
      useConversion({
        ...CONVERSION_ARGS,
        target,
        setTarget: (next) => view.rerender({ target: next }),
        onRoute,
        routes,
      }),
    { initialProps: { target: "parquet" } },
  );
  act(() => view.result.current.openPath("/d/orders.csv"));
  await waitFor(() => expect(view.result.current.phase).toMatchObject({ name: "ready" }));
  act(() => void view.result.current.startConvert());
  await waitFor(() => expect(pending).toHaveLength(1));
  return view.result;
}

describe("remembered route", () => {
  it("is recorded when the conversion finishes, not when it starts", async () => {
    const result = await converting();
    expect(onRoute).not.toHaveBeenCalled();
    await act(async () => pending.shift()!.resolve(outcome));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "done" }));
    expect(onRoute).toHaveBeenCalledExactlyOnceWith("csv", "parquet");
  });

  it("stays a table target when a PDF without a table is converted", async () => {
    const pdf = { pages: 1, positionedText: 4, images: 0, imageFallbackPages: 0, textPreview: "", diagnostics: [] };
    const finish = async (tables: number, to: string) => {
      onRoute.mockReset();
      mocks.invoke.mockImplementationOnce(() => Promise.resolve(inspection({ format: "pdf", pdf: { ...pdf, tables } })));
      const result = await converting({ pdf: { to, updatedAt: 1 } });
      await act(async () => pending.shift()!.resolve(outcome));
      await waitFor(() => expect(result.current.phase).toMatchObject({ name: "done" }));
      return onRoute.mock.calls.length;
    };
    expect(await finish(0, "xlsx")).toBe(0);
    expect(await finish(2, "xlsx")).toBe(1);
    expect(await finish(0, "markdown")).toBe(1);
  });

  it("is not recorded when the conversion fails or is cancelled", async () => {
    const result = await converting();
    await act(async () => pending.shift()!.reject({ kind: "cancelled", message: "", fields: {} }));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
    expect(onRoute).not.toHaveBeenCalled();
  });
});
