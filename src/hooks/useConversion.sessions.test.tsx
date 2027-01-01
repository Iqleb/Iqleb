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
  COMMAND_CONVERT_FILE,
  COMMAND_INSPECT_FILE,
  EVENT_CONVERT_PROGRESS,
  type ConvertOutcome,
} from "../ipc.generated";
import { historyEntry } from "../testing/sessionFixtures";
import { runRows } from "../sessions/runRows";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { inspection } from "../testing/inspection";

const fileInfo = inspection({ rowCount: 2, fileBytes: 10 });

const outcome = (path: string): ConvertOutcome => ({ rows: 2, inputBytes: 10, outputBytes: 5, durationMs: 1, outputPath: path });

function setup() {
  const setTarget = vi.fn();
  const view = renderHook(
    ({ target }) =>
      useConversion({
        ...CONVERSION_ARGS,
        target,
        setTarget,
      }),
    { initialProps: { target: "parquet" } },
  );
  return { ...view, setTarget };
}

async function open(result: { current: ReturnType<typeof useConversion> }, path: string) {
  act(() => result.current.openPath(path));
  await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path }));
}

let pending: { resolve: (value: ConvertOutcome) => void; reject: (reason: unknown) => void }[] = [];

beforeEach(() => {
  pending = [];
  mocks.listeners.clear();
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string) => {
    if (command === COMMAND_INSPECT_FILE) return Promise.resolve(fileInfo);
    if (command === COMMAND_CONVERT_FILE)
      return new Promise<ConvertOutcome>((resolve, reject) => pending.push({ resolve, reject }));
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

const convertCalls = () => mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_CONVERT_FILE);
const names = (result: { current: ReturnType<typeof useConversion> }) =>
  result.current.conversions.map((conversion) => conversion.phase.name);

const operationIds = () => convertCalls().map(([, args]) => (args as { operationId: string }).operationId);

async function twoRuns(result: { current: ReturnType<typeof useConversion> }, path: string, at: number) {
  await open(result, path);
  await act(async () => void result.current.startConvert());
  await act(async () => pending[at].reject({ kind: "cancelled", message: "stopped", fields: {} }));
  await act(async () => void result.current.startConvert());
  await act(async () => pending[at + 1].resolve(outcome(path.replace(".csv", ".parquet"))));
  expect(result.current.phase.name).toBe("done");
}

describe("useConversion sessions", () => {
  it("starts with one empty conversion that New conversion does not multiply", () => {
    const { result } = setup();
    expect(names(result)).toEqual(["idle"]);
    act(() => result.current.startNew());
    expect(names(result)).toEqual(["idle"]);
  });

  it("keeps the earlier conversion in the list when a new one starts", async () => {
    const { result } = setup();
    await open(result, "/d/a.csv");
    const first = result.current.selectedId;

    act(() => result.current.startNew());

    expect(names(result)).toEqual(["ready", "idle"]);
    expect(result.current.phase.name).toBe("idle");
    expect(result.current.selectedId).not.toBe(first);

    await open(result, "/d/b.csv");
    expect(result.current.conversions.map((conversion) => "path" in conversion.phase && conversion.phase.path)).toEqual([
      "/d/a.csv",
      "/d/b.csv",
    ]);
  });

  it("goes back to an earlier conversion with its own options and target", async () => {
    const { result, rerender, setTarget } = setup();
    await open(result, "/d/a.csv");
    const first = result.current.selectedId;
    act(() => result.current.setAllSheets(true));
    act(() => result.current.startNew());
    rerender({ target: "json" });
    await open(result, "/d/b.csv");
    expect(result.current.allSheets).toBe(false);
    setTarget.mockClear();

    act(() => result.current.select(first));

    expect(result.current.phase).toMatchObject({ name: "ready", path: "/d/a.csv" });
    expect(result.current.allSheets).toBe(true);
    expect(setTarget).toHaveBeenCalledWith("parquet");
    expect(names(result)).toEqual(["ready", "ready"]);
  });

  it("closing a conversion removes it and leaves the others", async () => {
    const { result } = setup();
    await open(result, "/d/a.csv");
    act(() => result.current.startNew());
    await open(result, "/d/b.csv");

    act(() => result.current.reset());

    expect(names(result)).toEqual(["ready", "idle"]);
    expect(result.current.phase.name).toBe("idle");
  });

  it("lets one conversion run and makes the other wait for it by name", async () => {
    const { result } = setup();
    await open(result, "/d/a.csv");
    const first = result.current.selectedId;
    await act(async () => void result.current.startConvert());
    expect(result.current.phase.name).toBe("converting");
    expect(result.current.waitFor).toBeNull();

    act(() => result.current.startNew());
    await open(result, "/d/b.csv");
    expect(result.current.waitFor).toBe("/d/a.csv");

    await act(async () => void result.current.startConvert());
    expect(convertCalls()).toHaveLength(1);
    expect(result.current.phase.name).toBe("ready");

    await act(async () => pending[0].resolve(outcome("/d/a.parquet")));
    expect(result.current.waitFor).toBeNull();
    expect(result.current.phase).toMatchObject({ name: "ready", path: "/d/b.csv" });
    expect(result.current.conversions.find((conversion) => conversion.id === first)?.phase).toMatchObject({
      name: "done",
      outcome: { outputPath: "/d/a.parquet" },
    });

    await act(async () => void result.current.startConvert());
    expect(convertCalls()).toHaveLength(2);
  });

  it("sends progress and a failure to the conversion that ran, not the one on screen", async () => {
    const { result } = setup();
    await open(result, "/d/a.csv");
    const first = result.current.selectedId;
    await act(async () => void result.current.startConvert());
    const operationId = (convertCalls()[0][1] as { operationId: string }).operationId;
    act(() => result.current.startNew());

    act(() => mocks.listeners.get(EVENT_CONVERT_PROGRESS)?.({ payload: { operationId, rows: 7, percent: 40 } }));
    const ran = () => result.current.conversions.find((conversion) => conversion.id === first);
    expect(ran()?.phase).toMatchObject({ name: "converting", rows: 7, percent: 40 });
    expect(ran()?.runIds).toEqual([operationId]);

    await act(async () => pending[0].reject({ kind: "cancelled", message: "stopped", fields: {} }));
    expect(ran()?.phase).toMatchObject({ name: "ready", lastOutcome: "stopped" });
    expect(ran()?.error?.kind).toBe("cancelled");
    expect(result.current.phase.name).toBe("idle");
    expect(result.current.error).toBeNull();
  });

  it("opens a history row as a past conversion and drops it when another is chosen", async () => {
    const { result } = setup();
    await open(result, "/d/a.csv");
    const first = result.current.selectedId;
    const entry = historyEntry({ id: "gui-old" });

    act(() => result.current.openPast(entry));
    expect(result.current.phase).toEqual({ name: "past", entry });
    expect(names(result)).toEqual(["ready", "past"]);
    const past = result.current.selectedId;
    act(() => result.current.openPast(entry));
    expect(result.current.selectedId).toBe(past);

    act(() => result.current.select(first));
    expect(names(result)).toEqual(["ready"]);
  });

  it("selects the open conversion when its own history row is chosen", async () => {
    const { result } = setup();
    await open(result, "/d/a.csv");
    const first = result.current.selectedId;
    await act(async () => void result.current.startConvert());
    const operationId = (convertCalls()[0][1] as { operationId: string }).operationId;
    await act(async () => pending[0].resolve(outcome("/d/a.parquet")));
    act(() => result.current.startNew());

    act(() => result.current.openPast(historyEntry({ id: operationId })));

    expect(result.current.selectedId).toBe(first);
    expect(result.current.phase.name).toBe("done");
  });

  it("keeps a finished conversion as its own row when another file is opened over it", async () => {
    const { result } = setup();
    await open(result, "/d/a.csv");
    const first = result.current.selectedId;
    await act(async () => void result.current.startConvert());
    const operationId = (convertCalls()[0][1] as { operationId: string }).operationId;
    await act(async () => pending[0].resolve(outcome("/d/a.parquet")));

    await open(result, "/d/b.csv");

    expect(result.current.selectedId).not.toBe(first);
    expect(names(result)).toEqual(["done", "ready"]);
    const history = [historyEntry({ id: operationId, name: "a.csv" }), historyEntry({ id: "older", name: "old.csv" })];
    const rows = runRows(result.current.conversions, result.current.selectedId, history, "parquet");
    expect(rows.map((row) => [row.name, row.status])).toEqual([
      ["b.csv", "waiting"],
      ["a.csv", "done"],
      ["old.csv", "done"],
    ]);
  });
});

describe("useConversion remove from the list", () => {
  it("hands back both run ids of a conversion that ran twice, drops its row and shows the start screen", async () => {
    const { result } = setup();
    await twoRuns(result, "/d/a.csv", 0);
    const history = operationIds().map((id) => historyEntry({ id }));
    expect(runRows(result.current.conversions, result.current.selectedId, history, "parquet")).toHaveLength(1);

    let gone: ReturnType<typeof result.current.remove> = null;
    act(() => {
      gone = result.current.remove();
    });

    expect(gone).toEqual({ ids: operationIds(), name: "a.csv" });
    expect(operationIds()).toHaveLength(2);
    expect(names(result)).toEqual(["idle"]);
    expect(result.current.phase.name).toBe("idle");
    expect(runRows(result.current.conversions, result.current.selectedId, [], "parquet")).toEqual([]);
  });

  it("shows the conversion before the removed one, with its own target", async () => {
    const { result, setTarget } = setup();
    await twoRuns(result, "/d/a.csv", 0);
    const first = result.current.selectedId;
    act(() => result.current.startNew());
    await open(result, "/d/b.csv");
    setTarget.mockClear();

    act(() => void result.current.remove());

    expect(result.current.selectedId).toBe(first);
    expect(result.current.phase).toMatchObject({ name: "done", path: "/d/a.csv" });
    expect(names(result)).toEqual(["done"]);
    expect(setTarget).toHaveBeenCalledWith("parquet");
  });

  it("removes an opened past row by its entry id", () => {
    const { result } = setup();
    const entry = historyEntry({ id: "gui-7", name: "old.csv", inputs: ["/data/old.csv"] });
    act(() => result.current.openPast(entry));
    expect(result.current.phase.name).toBe("past");

    let gone: ReturnType<typeof result.current.remove> = null;
    act(() => {
      gone = result.current.remove();
    });

    expect(gone).toEqual({ ids: ["gui-7"], name: "old.csv" });
    expect(result.current.phase.name).toBe("idle");
  });

  it("names a stored folder run that it removed by its folder", () => {
    const { result } = setup();
    act(() => result.current.openPast(historyEntry({ id: "gui-8", name: "shoot", inputs: ["/d/shoot/a.csv", "/d/shoot/b.csv"], inputCount: 2 })));
    let gone: ReturnType<typeof result.current.remove> = null;
    act(() => {
      gone = result.current.remove();
    });
    expect(gone).toEqual({ ids: ["gui-8"], name: "shoot" });
  });

  it("removes a file that never ran with no run ids", async () => {
    const { result } = setup();
    await open(result, "/d/a.csv");

    let gone: ReturnType<typeof result.current.remove> = null;
    act(() => {
      gone = result.current.remove();
    });

    expect(gone).toEqual({ ids: [], name: "a.csv" });
    expect(names(result)).toEqual(["idle"]);
  });

  it("refuses while the shown conversion is running", async () => {
    const { result } = setup();
    await open(result, "/d/a.csv");
    await act(async () => void result.current.startConvert());

    let gone: ReturnType<typeof result.current.remove> = { ids: [], name: "" };
    act(() => {
      gone = result.current.remove();
    });

    expect(gone).toBeNull();
    expect(result.current.phase.name).toBe("converting");
    await act(async () => pending[0].resolve(outcome("/d/a.parquet")));
  });
});
