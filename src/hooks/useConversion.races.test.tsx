import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import {
  COMMAND_CONVERT_FILE,
  COMMAND_INSPECT_FILE,
  COMMAND_PLAN_FOLDER,
  type DesktopInspection,
  type FolderPlan,
} from "../ipc.generated";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { deferred } from "../testing/deferred";
import { inspection } from "../testing/inspection";
import { historyEntry } from "../testing/sessionFixtures";
import { useConversion } from "./useConversion";

const A = "/d/a.csv";
const B = "/d/b.csv";
const C = "/d/c.csv";
const D1 = "/d/folder-one";
const D2 = "/d/folder-two";

let inspectQueue: { path: string; d: ReturnType<typeof deferred<DesktopInspection>> }[] = [];
let planQueue: { paths: string[]; d: ReturnType<typeof deferred<FolderPlan>> }[] = [];
let convertQueue: { d: ReturnType<typeof deferred<unknown>> }[] = [];

beforeEach(() => {
  inspectQueue = [];
  planQueue = [];
  convertQueue = [];
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: { path?: string; paths?: string[] }) => {
    if (command === COMMAND_INSPECT_FILE) {
      const d = deferred<DesktopInspection>();
      inspectQueue.push({ path: args.path!, d });
      return d.promise;
    }
    if (command === COMMAND_PLAN_FOLDER) {
      const d = deferred<FolderPlan>();
      planQueue.push({ paths: args.paths!, d });
      return d.promise;
    }
    if (command === COMMAND_CONVERT_FILE) {
      const d = deferred();
      convertQueue.push({ d });
      return d.promise;
    }
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

function setup(initialTarget = "parquet") {
  const setTarget = vi.fn();
  const view = renderHook(
    ({ target }) =>
      useConversion({
        ...CONVERSION_ARGS,
        target,
        setTarget: (next) => {
          setTarget(next);
          view.rerender({ target: next });
        },
      }),
    { initialProps: { target: initialTarget } },
  );
  return { ...view, setTarget };
}

describe("useConversion race conditions", () => {
  it("drops stale out-of-order inspect_file answers during rapid openPath switches", async () => {
    const { result } = setup();

    act(() => {
      result.current.openPath(A);
      result.current.openPath(B);
      result.current.openPath(A);
    });

    expect(inspectQueue.map((item) => item.path)).toEqual([A, B, A]);
    expect(result.current.phase).toMatchObject({ name: "inspecting", path: A });

    const infoA1 = inspection({ rowCount: 1, fileBytes: 11 });
    const infoB = inspection({ rowCount: 2, fileBytes: 22 });
    const infoA2 = inspection({ rowCount: 3, fileBytes: 33 });

    await act(async () => {
      inspectQueue[2].d.resolve(infoA2);
    });
    expect(result.current.phase).toMatchObject({ name: "ready", path: A, info: { rowCount: 3 } });

    await act(async () => {
      inspectQueue[1].d.resolve(infoB);
      inspectQueue[0].d.resolve(infoA1);
    });

    expect(result.current.phase).toMatchObject({ name: "ready", path: A, info: { rowCount: 3 } });
    expect(result.current.error).toBeNull();
    expect(result.current.notOpened).toBeNull();
  });

  it("ignores a late plan_folder resolution after openPath switches to a file", async () => {
    const { result } = setup();

    act(() => result.current.openFolder(D1));
    expect(planQueue).toHaveLength(1);

    act(() => result.current.openPath(B));
    expect(inspectQueue).toHaveLength(1);
    await act(async () => {
      inspectQueue[0].d.resolve(inspection({ rowCount: 5 }));
    });
    expect(result.current.phase).toMatchObject({ name: "ready", path: B });

    await act(async () => {
      planQueue[0].d.resolve({
        root: D1,
        files: [{ path: `${D1}/x.csv`, rel: "x.csv", bytes: 10, format: "csv", family: "tabular" }],
      });
    });

    expect(result.current.phase).toMatchObject({ name: "ready", path: B });
    expect(result.current.conversions).toHaveLength(1);
  });

  it("ignores a late plan_folder rejection after openPath switches to a file", async () => {
    const { result } = setup();

    act(() => result.current.openFolder(D1));
    act(() => result.current.openPath(B));
    await act(async () => {
      inspectQueue[0].d.resolve(inspection({ rowCount: 5 }));
    });
    expect(result.current.phase).toMatchObject({ name: "ready", path: B });

    await act(async () => {
      planQueue[0].d.reject({ kind: "read-failed", message: "missing folder", fields: {} });
    });

    expect(result.current.phase).toMatchObject({ name: "ready", path: B });
    expect(result.current.error).toBeNull();
  });

  it("ignores an older plan_folder resolution when a second folder is opened", async () => {
    const { result } = setup();

    act(() => {
      result.current.openFolder(D1);
      result.current.openFolder(D2);
    });
    expect(planQueue).toHaveLength(2);

    await act(async () => {
      planQueue[1].d.resolve({
        root: D2,
        files: [{ path: `${D2}/two.csv`, rel: "two.csv", bytes: 10, format: "csv", family: "tabular" }],
      });
    });
    expect(result.current.phase).toMatchObject({ name: "plan", root: D2 });

    await act(async () => {
      planQueue[0].d.resolve({
        root: D1,
        files: [{ path: `${D1}/one.csv`, rel: "one.csv", bytes: 10, format: "csv", family: "tabular" }],
      });
    });

    expect(result.current.phase).toMatchObject({ name: "plan", root: D2 });
    expect(result.current.conversions).toHaveLength(1);
  });

  it("ignores a late plan_folder resolution after reset", async () => {
    const { result } = setup();

    act(() => result.current.openPath(A));
    await act(async () => {
      inspectQueue[0].d.resolve(inspection({ rowCount: 4 }));
    });

    act(() => result.current.openFolder(D1));
    act(() => result.current.reset());
    expect(result.current.phase).toEqual({ name: "idle" });

    await act(async () => {
      planQueue[0].d.resolve({
        root: D1,
        files: [{ path: `${D1}/one.csv`, rel: "one.csv", bytes: 10, format: "csv", family: "tabular" }],
      });
    });

    expect(result.current.phase).toEqual({ name: "idle" });
  });

  it("honors startNew immediately after openPath in the same tick and drops the abandoned inspection", async () => {
    const { result } = setup();

    act(() => {
      result.current.openPath(A);
      result.current.startNew();
    });

    expect(result.current.phase).toEqual({ name: "idle" });

    await act(async () => {
      inspectQueue[0].d.resolve(inspection({ rowCount: 2 }));
    });

    expect(result.current.phase).toEqual({ name: "idle" });
  });

  it("synchronously commits openPast -> convertPastAgain -> select without stale phaseRef or targetRef leaks", async () => {
    const { result } = setup("parquet");

    act(() => result.current.openPath(A));
    await act(async () => {
      inspectQueue[0].d.resolve(inspection({ rowCount: 2 }));
    });
    const aId = result.current.selectedId;
    const entry = historyEntry({ id: "old-run", name: "c.tsv", inputs: [C], from: "tsv", to: "csv" });

    act(() => {
      result.current.openPast(entry);
      result.current.convertPastAgain();
    });

    expect(result.current.phase).toMatchObject({ name: "inspecting", path: C });
    expect(inspectQueue.at(-1)?.path).toBe(C);

    act(() => {
      result.current.select(aId);
    });

    expect(result.current.phase).toMatchObject({ name: "ready", path: A });

    await act(async () => {
      inspectQueue.at(-1)!.d.resolve(inspection({ format: "tsv", rowCount: 2 }));
    });

    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path: A }));
    expect(convertQueue).toHaveLength(0);
  });

  it("keeps convertPastAgain target and starts converting when inspect_file resolves immediately", async () => {
    const { result } = setup("parquet");
    const entry = historyEntry({ id: "old-run", name: "c.tsv", inputs: [C], from: "tsv", to: "csv" });

    act(() => {
      result.current.openPast(entry);
      result.current.convertPastAgain();
    });

    await act(async () => {
      inspectQueue[0].d.resolve(inspection({ format: "tsv", rowCount: 2 }));
    });

    await waitFor(() => expect(convertQueue).toHaveLength(1));
    expect(mocks.invoke).toHaveBeenCalledWith(
      COMMAND_CONVERT_FILE,
      expect.objectContaining({ input: C, to: "csv" }),
    );
  });

  it("drops a stale inspection when switching away from a ready file through another file in one tick", async () => {
    const { result } = setup();

    act(() => result.current.openPath(A));
    await act(async () => {
      inspectQueue[0].d.resolve(inspection({ rowCount: 1 }));
    });
    expect(result.current.phase).toMatchObject({ name: "ready", path: A });

    act(() => {
      result.current.openPath(B);
      result.current.openPath(C);
    });

    expect(result.current.phase).toMatchObject({ name: "inspecting", path: C });

    await act(async () => {
      inspectQueue[2].d.resolve(inspection({ rowCount: 3 }));
      inspectQueue[1].d.resolve(inspection({ rowCount: 2 }));
    });

    expect(result.current.phase).toMatchObject({ name: "ready", path: C, info: { rowCount: 3 } });
    expect(result.current.conversions.map((conversion) => conversion.phase)).toMatchObject([
      { name: "ready", path: A },
      { name: "ready", path: C },
    ]);
  });
});
