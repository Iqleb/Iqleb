import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { COMMAND_CONVERT_FILE, COMMAND_INSPECT_FILE, type ConvertOutcome } from "../ipc.generated";
import { NO_DIALECT } from "../state";
import { inspection } from "../testing/inspection";
import { useConversion, type ConversionEvent } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";

const outcome: ConvertOutcome = { rows: 2, inputBytes: 10, outputBytes: 5, outputPath: "/d/orders.parquet", durationMs: 12 };

let convert: () => Promise<ConvertOutcome>;

beforeEach(() => {
  convert = () => Promise.resolve(outcome);
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: { path?: string }) => {
    if (command === COMMAND_INSPECT_FILE) return Promise.resolve(inspection({ format: args.path?.endsWith(".dat") ? "fwf" : "csv" }));
    if (command === COMMAND_CONVERT_FILE) return convert();
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

function setup() {
  const events: ConversionEvent[] = [];
  const view = renderHook(() =>
    useConversion({
      ...CONVERSION_ARGS,
      target: "parquet",
      setTarget: () => {},
      onRun: (event) => events.push(event),
    }),
  );
  return { ...view, events };
}

async function open(result: { current: ReturnType<typeof useConversion> }) {
  act(() => result.current.openPath("/d/orders.csv"));
  await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
}

describe("the run events a conversion reports", () => {
  it("reports the opened file, then the exact request it sends and the outcome", async () => {
    const { result, events } = setup();
    await open(result);
    const request = result.current.request!;
    expect(request).toMatchObject({ command: "convert_file", args: { input: "/d/orders.csv", to: "parquet" } });
    act(() => void result.current.startConvert());
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "done" }));
    expect(events.map((event) => event.kind)).toEqual(["opened", "started", "converted"]);
    expect(events[1]).toMatchObject({ kind: "started", request });
    const sent = mocks.invoke.mock.calls.find(([command]) => command === COMMAND_CONVERT_FILE)!;
    expect(sent[1]).toEqual({ ...request.args, operationId: expect.any(String) });
    expect(events[2]).toMatchObject({ kind: "converted", input: "/d/orders.csv", outcome });
  });

  it("reports a file that needs a layout as opened once, when it is first read", async () => {
    const { result, events } = setup();
    act(() => result.current.openPath("/d/orders.dat"));
    expect(events).toEqual([]);
    for (const [fixedWidths, phase] of [["3,4", "ready"], ["", "unread"], ["3,5", "ready"]]) {
      act(() => result.current.applyDialect({ ...NO_DIALECT, fixedWidths }));
      await waitFor(() => expect(result.current.phase).toMatchObject({ name: phase }));
      expect(events).toMatchObject([{ kind: "opened", path: "/d/orders.dat" }]);
    }
  });

  it("reports a file as opened again when it is opened again", async () => {
    const { result, events } = setup();
    await open(result);
    await open(result);
    await waitFor(() => expect(events.map((event) => event.kind)).toEqual(["opened", "opened"]));
  });

  it("reports a failed run and sends no log text to the engine", async () => {
    convert = () => Promise.reject({ kind: "cancelled", message: "", fields: {} });
    const { result, events } = setup();
    await open(result);
    act(() => void result.current.startConvert());
    await waitFor(() => expect(events.at(-1)).toMatchObject({ kind: "failed", input: "/d/orders.csv", error: { kind: "cancelled" } }));
    const sentText = JSON.stringify(mocks.invoke.mock.calls);
    expect(sentText).not.toContain("terminal");
    expect(sentText).not.toContain("iqleb convert");
  });
});
