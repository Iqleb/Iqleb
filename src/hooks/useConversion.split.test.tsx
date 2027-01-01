import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  drop: undefined as undefined | ((event: { payload: unknown }) => void),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: (handler: (event: { payload: unknown }) => void) => {
      mocks.drop = handler;
      return Promise.resolve(() => {});
    },
  }),
}));

import {
  COMMAND_CANCEL_CONVERSION,
  COMMAND_CONVERT_FILE,
  COMMAND_INSPECT_FILE,
  COMMAND_PLAN_SPLIT,
  type DesktopInspection,
  type SavingArgs,
  type SplitPlan,
} from "../ipc.generated";
import { XLSX_MAX_DATA_ROWS } from "../messages";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { deferred } from "../testing/deferred";
import { inspection } from "../testing/inspection";
import { useConversion } from "./useConversion";

const NO_STATS = { nullCount: null, min: null, max: null, distinct: null, distinctExact: false };
const PATH = "/d/orders.csv";
const LONG = 2_500_000;
const planOf = (rows: number): SplitPlan => ({
  rows,
  values: null,
  sheetLimit: 200,
  tooManySheets: false,
  sheets: Array.from({ length: Math.ceil(rows / XLSX_MAX_DATA_ROWS) }, (_, i) => ({ name: `orders ${i + 1}`, rows: 1, followOn: i > 0 })),
});

let info: DesktopInspection;
let count: ReturnType<typeof deferred<SplitPlan>>;
const calls = (command: string) => mocks.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

beforeEach(() => {
  info = inspection({ fileBytes: 200_000_000, columns: [{ name: "city", type: "string", stats: NO_STATS }] });
  count = deferred<SplitPlan>();
  mocks.invoke.mockReset().mockImplementation((command: string) => {
    if (command === COMMAND_INSPECT_FILE) return Promise.resolve(info);
    if (command === COMMAND_PLAN_SPLIT) return count.promise;
    if (command === COMMAND_CONVERT_FILE) return new Promise(() => {});
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

async function opened(target = "xlsx", onDrop = false, saving?: SavingArgs) {
  const view = renderHook(
    ({ target }) =>
      useConversion({
        ...CONVERSION_ARGS,
        saving,
        target,
        setTarget: (next) => view.rerender({ target: next }),
        propose: () => target,
        routes: onDrop ? { csv: { to: target, updatedAt: 1, onDrop: true } } : {},
      }),
    { initialProps: { target } },
  );
  if (onDrop) act(() => mocks.drop!({ payload: { type: "drop", paths: [PATH] } }));
  else act(() => view.result.current.openPath(PATH));
  if (!onDrop) await waitFor(() => expect(view.result.current.phase.name).toBe("ready"));
  return view;
}

const press = (result: { current: ReturnType<typeof useConversion> }) => act(async () => void result.current.startConvert());

describe("a table that may be too long for one sheet", () => {
  it("is counted before anything starts, then asks", async () => {
    const { result } = await opened();
    await press(result);
    expect(result.current.rowQuestion).toMatchObject({ status: "counting" });
    await waitFor(() => expect(calls(COMMAND_PLAN_SPLIT)).toHaveLength(1));
    expect(calls(COMMAND_PLAN_SPLIT)[0]).toMatchObject({ input: PATH, split: { by: "rows" } });
    await act(async () => count.resolve(planOf(LONG)));
    expect(result.current.rowQuestion).toEqual({ status: "asked", rows: LONG, atLeast: false, sheets: 3 });
    expect(result.current.phase.name).toBe("ready");
    expect(result.current.error).toBeNull();
    expect(calls(COMMAND_CONVERT_FILE)).toEqual([]);
  });

  it("starts by itself when it fits, and once only", async () => {
    const { result } = await opened();
    await press(result);
    await waitFor(() => expect(calls(COMMAND_PLAN_SPLIT)).toHaveLength(1));
    await act(async () => count.resolve(planOf(XLSX_MAX_DATA_ROWS)));
    await waitFor(() => expect(result.current.phase.name).toBe("converting"));
    expect(calls(COMMAND_CONVERT_FILE)).toHaveLength(1);
    expect(calls(COMMAND_CONVERT_FILE)[0].extras?.split).toBeUndefined();
    expect(result.current.rowQuestion).toBeNull();
  });

  it("starts when the count fails, so that the conversion gives the reason", async () => {
    const { result } = await opened();
    await press(result);
    await waitFor(() => expect(calls(COMMAND_PLAN_SPLIT)).toHaveLength(1));
    await act(async () => count.reject({ kind: "read-failed", message: "bad", fields: {} }));
    await waitFor(() => expect(calls(COMMAND_CONVERT_FILE)).toHaveLength(1));
  });

  it("starts nothing when the count was cancelled elsewhere", async () => {
    const { result } = await opened();
    await press(result);
    await waitFor(() => expect(calls(COMMAND_PLAN_SPLIT)).toHaveLength(1));
    await act(async () => count.reject({ kind: "cancelled", message: "cancelled", fields: {} }));
    expect(result.current.rowQuestion).toBeNull();
    expect(result.current.phase.name).toBe("ready");
    expect(calls(COMMAND_CONVERT_FILE)).toEqual([]);
  });

  it("counts again when a failed conversion is tried again", async () => {
    mocks.invoke.mockImplementation((command: string) => {
      if (command === COMMAND_INSPECT_FILE) return Promise.resolve(info);
      if (command === COMMAND_PLAN_SPLIT) return count.promise;
      if (command === COMMAND_CONVERT_FILE) return Promise.reject({ kind: "io", message: "locked", fields: {} });
      return Promise.resolve(null);
    });
    const { result } = await opened();
    await press(result);
    await waitFor(() => expect(calls(COMMAND_PLAN_SPLIT)).toHaveLength(1));
    await act(async () => count.reject({ kind: "io", message: "locked", fields: {} }));
    await waitFor(() => expect(result.current.error).not.toBeNull());
    count = deferred<SplitPlan>();
    await press(result);
    await waitFor(() => expect(calls(COMMAND_PLAN_SPLIT)).toHaveLength(2));
    await act(async () => count.resolve(planOf(LONG)));
    expect(result.current.rowQuestion).toMatchObject({ status: "asked", sheets: 3 });
    expect(calls(COMMAND_CONVERT_FILE)).toHaveLength(1);
  });

  it("stops the count on Cancel and starts nothing", async () => {
    const { result } = await opened();
    await press(result);
    await waitFor(() => expect(calls(COMMAND_PLAN_SPLIT)).toHaveLength(1));
    act(() => result.current.rowAnswers.onCancel());
    const [{ operationId }] = calls(COMMAND_PLAN_SPLIT);
    expect(calls(COMMAND_CANCEL_CONVERSION)).toEqual([{ operationId }]);
    await act(async () => count.resolve(planOf(LONG)));
    expect(result.current.rowQuestion).toBeNull();
    expect(calls(COMMAND_CONVERT_FILE)).toEqual([]);
  });

  it("forgets the question when the target changes, also after changing back", async () => {
    info = { ...info, rowCount: LONG };
    const view = await opened();
    await press(view.result);
    expect(view.result.current.rowQuestion).toMatchObject({ status: "asked" });
    view.rerender({ target: "parquet" });
    expect(view.result.current.rowQuestion).toBeNull();
    view.rerender({ target: "xlsx" });
    expect(view.result.current.rowQuestion).toBeNull();
    expect(calls(COMMAND_CONVERT_FILE)).toEqual([]);
  });

  it("asks at once when the row count is known", async () => {
    info = { ...info, rowCount: LONG };
    const { result } = await opened();
    await press(result);
    expect(result.current.rowQuestion).toEqual({ status: "asked", rows: LONG, atLeast: false, sheets: 3 });
    expect(calls(COMMAND_PLAN_SPLIT)).toEqual([]);
  });

  it("offers no split when even that needs too many sheets", async () => {
    const { result } = await opened();
    await press(result);
    await waitFor(() => expect(calls(COMMAND_PLAN_SPLIT)).toHaveLength(1));
    await act(async () => count.resolve({ ...planOf(0), rows: null, tooManySheets: true }));
    expect(result.current.rowQuestion).toEqual({ status: "asked", rows: 200 * XLSX_MAX_DATA_ROWS, atLeast: true, sheets: null });
  });

  it("asks a dropped file too instead of starting and failing", async () => {
    const { result } = await opened("xlsx", true);
    await waitFor(() => expect(calls(COMMAND_PLAN_SPLIT)).toHaveLength(1));
    await act(async () => count.resolve(planOf(LONG)));
    expect(result.current.rowQuestion).toMatchObject({ status: "asked", sheets: 3 });
    expect(calls(COMMAND_CONVERT_FILE)).toEqual([]);
  });

  it("keeps an existing workbook when a dropped file continues on more sheets", async () => {
    const { result } = await opened("xlsx", true, { onExisting: "replace" });
    await waitFor(() => expect(calls(COMMAND_PLAN_SPLIT)).toHaveLength(1));
    await act(async () => count.resolve(planOf(LONG)));
    act(() => result.current.rowAnswers.onContinue());
    await waitFor(() => expect(calls(COMMAND_CONVERT_FILE)).toHaveLength(1));
    const [{ extras }] = calls(COMMAND_CONVERT_FILE);
    expect(extras.split).toEqual({ by: "rows" });
    expect(extras.saving?.onExisting).not.toBe("replace");
  });

  it.each([
    ["another target", { rowCount: LONG }, "parquet"],
    ["a small text file", { fileBytes: XLSX_MAX_DATA_ROWS }, "xlsx"],
    ["a table known to fit", { rowCount: XLSX_MAX_DATA_ROWS }, "xlsx"],
  ])("does not ask or count for %s", async (_, over, target) => {
    info = { ...info, ...over };
    const { result } = await opened(target);
    await press(result);
    expect(calls(COMMAND_CONVERT_FILE)).toHaveLength(1);
    expect(calls(COMMAND_PLAN_SPLIT)).toEqual([]);
  });
});

describe("the answers", () => {
  beforeEach(() => {
    info = { ...info, rowCount: LONG };
  });

  it("continues on more sheets", async () => {
    const { result } = await opened();
    await press(result);
    act(() => result.current.rowAnswers.onContinue());
    await waitFor(() => expect(calls(COMMAND_CONVERT_FILE)).toHaveLength(1));
    expect(calls(COMMAND_CONVERT_FILE)[0].extras).toEqual({ split: { by: "rows" } });
  });

  it("waits for a column, previews it and converts with the same choice", async () => {
    const { result } = await opened();
    await press(result);
    act(() => result.current.rowAnswers.onColumn());
    expect(result.current.rowQuestion).toBeNull();
    expect(result.current.split).toEqual({ by: "column", column: null });
    await press(result);
    expect(calls(COMMAND_CONVERT_FILE)).toEqual([]);
    act(() => result.current.setSplit({ by: "column", column: "city" }));
    await waitFor(() => expect(calls(COMMAND_PLAN_SPLIT)).toHaveLength(1));
    const { operationId, ...planned } = calls(COMMAND_PLAN_SPLIT)[0];
    await act(async () => count.resolve(planOf(LONG)));
    expect(result.current.splitPlan).toMatchObject({ status: "ready" });
    await press(result);
    const [sent] = calls(COMMAND_CONVERT_FILE);
    expect({ input: sent.input, sheet: sent.sheet, dialect: sent.dialect, columnTypes: sent.extras.columnTypes, split: sent.extras.split }).toEqual({
      sheet: undefined,
      columnTypes: undefined,
      ...planned,
    });
  });
});

it("waits for a new column when the table has no column of the chosen name", async () => {
  const { result } = await opened();
  act(() => result.current.setSplit({ by: "column", column: "0" }));
  expect(result.current.split).toEqual({ by: "column", column: null });
  await press(result);
  expect(calls(COMMAND_CONVERT_FILE)).toEqual([]);
  expect(calls(COMMAND_PLAN_SPLIT)).toEqual([]);
});

it("starts each opened file without a split", async () => {
  const { result } = await opened();
  act(() => result.current.setSplit({ by: "rows" }));
  act(() => result.current.openPath("/d/next.csv"));
  await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path: "/d/next.csv" }));
  expect(result.current.split).toBeNull();
});
