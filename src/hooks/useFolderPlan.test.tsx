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
  getCurrentWebview: () => ({
    onDragDropEvent: (handler: (event: { payload: unknown }) => void) => {
      mocks.listeners.set("drag-drop", handler);
      return Promise.resolve(() => {});
    },
  }),
}));

import { SKIP, failures, tally, type PlanPhase } from "../components/plan/model";
import { makeTranslator } from "../i18n";
import {
  COMMAND_CANCEL_CONVERSION,
  COMMAND_CONVERT_COMBINED_PDF,
  COMMAND_CONVERT_PLAN,
  COMMAND_INSPECT_FILE,
  COMMAND_PLAN_FOLDER,
  type BatchFileOutcome,
  type FolderPlan,
  type PlanItem,
} from "../ipc.generated";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { PLAN } from "../testing/folderPlan";

const t = makeTranslator("en");
let runs: { items: PlanItem[]; resolve: (value: BatchFileOutcome[]) => void }[] = [];
const ok = (input: string, index = 0): BatchFileOutcome => ({ index, input, ok: true, outputPath: `${input}.out`, outputBytes: 3 });
const cancelled = (input: string, index = 0): BatchFileOutcome => ({
  index,
  input,
  ok: false,
  error: { kind: "cancelled", message: "", fields: {} },
});

beforeEach(() => {
  runs = [];
  mocks.listeners.clear();
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: { items: PlanItem[] }) => {
    if (command === COMMAND_PLAN_FOLDER) return Promise.resolve(PLAN);
    if (command === COMMAND_CONVERT_PLAN) return new Promise((resolve) => runs.push({ items: args.items, resolve }));
    return Promise.resolve(true);
  });
});

afterEach(cleanup);

function conversion(saving?: { folder?: string; onExisting: "replace" }) {
  return renderHook(() =>
    useConversion({
      ...CONVERSION_ARGS,
      t,
      target: "",
      setTarget: () => {},
      routes: { csv: { to: "parquet", updatedAt: 1 } },
      saving,
    }),
  );
}

async function opened() {
  const view = conversion();
  act(() => view.result.current.openFolder("/d/shoot"));
  await waitFor(() => expect(view.result.current.phase.name).toBe("plan"));
  return view.result;
}

const plan = (result: { current: { phase: unknown } }) => result.current.phase as PlanPhase;
const sent = () => runs[runs.length - 1].items;

describe("a folder opens as one plan", () => {
  it("asks the engine for the folder's plan and offers each kind its remembered or stable target", async () => {
    const result = await opened();
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_PLAN_FOLDER, { paths: ["/d/shoot"] });
    expect(plan(result).kinds).toEqual({ csv: "parquet", jpeg: expect.any(String) });
    expect(plan(result).kinds.jpeg).not.toBe(SKIP);
  });
});

describe("convert_plan receives the plan's items", () => {
  it("sends every file of a kind with its kind's target and leaves skipped files out", async () => {
    const result = await opened();
    act(() => result.current.chooseKind("jpeg", "png"));
    await act(async () => void result.current.convertPlan());
    expect(sent()).toEqual([
      { input: "/d/shoot/a.csv", to: "parquet" },
      { input: "/d/shoot/b.csv", to: "parquet" },
      { input: "/d/shoot/c.csv", to: "parquet" },
      { input: "/d/shoot/x.jpg", to: "png" },
      { input: "/d/shoot/y.jpg", to: "png" },
    ]);
  });

  it("a kind set to Skip sends none of its files", async () => {
    const result = await opened();
    act(() => result.current.chooseKind("jpeg", SKIP));
    await act(async () => void result.current.convertPlan());
    expect(sent().map((item) => item.input)).toEqual(["/d/shoot/a.csv", "/d/shoot/b.csv", "/d/shoot/c.csv"]);
  });

  it("a file set on its own overrides its kind, and Skip on one file leaves only that file out", async () => {
    const result = await opened();
    act(() => result.current.chooseKind("jpeg", "png"));
    act(() => result.current.chooseFile("/d/shoot/b.csv", "xlsx"));
    act(() => result.current.chooseFile("/d/shoot/y.jpg", SKIP));
    await act(async () => void result.current.convertPlan());
    expect(sent()).toEqual([
      { input: "/d/shoot/a.csv", to: "parquet" },
      { input: "/d/shoot/b.csv", to: "xlsx" },
      { input: "/d/shoot/c.csv", to: "parquet" },
      { input: "/d/shoot/x.jpg", to: "png" },
    ]);
  });

  it("choosing Same as the others again puts a file back under its kind", async () => {
    const result = await opened();
    act(() => result.current.chooseFile("/d/shoot/b.csv", "xlsx"));
    act(() => result.current.chooseFile("/d/shoot/b.csv", null));
    expect(plan(result).files).toEqual({});
  });
});

describe("a plan with nothing to convert", () => {
  it("Convert does not start a run when every kind is skipped", async () => {
    const result = await opened();
    act(() => {
      result.current.chooseKind("csv", SKIP);
      result.current.chooseKind("jpeg", SKIP);
    });
    await act(async () => void result.current.convertPlan());
    expect(runs).toEqual([]);
    expect(plan(result)).toMatchObject({ started: false, finished: false });
  });
});

describe("a running plan counts, stops and converts the rest", () => {
  it("counts finished files as batch-file-done events arrive", async () => {
    const result = await opened();
    await act(async () => void result.current.convertPlan());
    act(() => mocks.listeners.get("batch-file-done")!({ payload: ok("/d/shoot/a.csv", 0) }));
    act(() => mocks.listeners.get("batch-file-done")!({ payload: ok("/d/shoot/b.csv", 1) }));
    await waitFor(() => expect(plan(result).results).toHaveLength(2));
    const sum = tally(plan(result));
    expect(t("planConverting", { count: sum.total, done: sum.processed, total: sum.total })).toBe("Converting 2 of 5…");
  });

  it("marks the files its own run has started, counting only the files that run sent", async () => {
    const result = await opened();
    const start = (operationId: string | null, index: number) =>
      act(() => mocks.listeners.get("plan-file-started")!({ payload: { operationId, index } }));
    await act(async () => void result.current.convertPlan());
    const first = plan(result).operationId;
    start(first, 1);
    start(first, 0);
    await waitFor(() => expect(plan(result).underway).toEqual(["/d/shoot/b.csv", "/d/shoot/a.csv"]));
    const items = sent();
    await act(async () => runs[0].resolve(items.map((item, at) => (at < 3 ? ok(item.input, at) : cancelled(item.input, at)))));
    await act(async () => void result.current.convertRest());
    expect(plan(result).underway).toEqual([]);
    start(first, 1);
    start(plan(result).operationId, 1);
    await waitFor(() => expect(plan(result).underway).toEqual([items[4].input]));
  });

  it("Cancel asks the engine to stop, and Convert the rest sends only the files not started", async () => {
    const result = await opened();
    await act(async () => void result.current.convertPlan());
    const items = sent();
    await act(async () => void result.current.cancelQueue());
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_CANCEL_CONVERSION, { operationId: plan(result).operationId });
    await act(async () =>
      runs[0].resolve([
        ok(items[0].input, 0),
        ok(items[1].input, 1),
        { ...ok(items[2].input, 2), ok: false, outputPath: undefined, error: { kind: "internal", message: "", fields: {} } },
        cancelled(items[3].input, 3),
        cancelled(items[4].input, 4),
      ]),
    );
    expect(plan(result).finished).toBe(true);
    expect(tally(plan(result))).toMatchObject({ total: 5, written: 2, failed: 1, notStarted: 2 });
    await act(async () => void result.current.convertRest());
    expect(sent()).toEqual([items[3], items[4]]);
    await act(async () => runs[1].resolve([ok(items[3].input, 0), ok(items[4].input, 1)]));
    expect(tally(plan(result))).toMatchObject({ total: 5, written: 4, failed: 1, notStarted: 0 });
  });

  it("Change and convert again returns to the same choices", async () => {
    const result = await opened();
    act(() => result.current.chooseKind("jpeg", SKIP));
    await act(async () => void result.current.convertPlan());
    await act(async () => runs[0].resolve(sent().map((item, index) => ok(item.input, index))));
    act(() => result.current.changeAgain());
    expect(plan(result)).toMatchObject({ started: false, finished: false, kinds: { jpeg: SKIP }, results: [] });
  });
});

describe("failed files are tried again", () => {
  const broken = (input: string, index: number, kind = "io"): BatchFileOutcome => ({
    index,
    input,
    ok: false,
    error: { kind, message: "", fields: {} },
  });

  async function ranWith(outcomes: (items: PlanItem[]) => BatchFileOutcome[]) {
    const result = await opened();
    await act(async () => void result.current.convertPlan());
    const items = sent();
    await act(async () => runs[0].resolve(outcomes(items)));
    return { result, items };
  }

  it("Try again sends that one file, and a retry that succeeds removes its row and raises the converted count", async () => {
    const { result, items } = await ranWith((items) =>
      items.map((item, index) => (item.input === "/d/shoot/x.jpg" ? broken(item.input, index) : ok(item.input, index))),
    );
    expect(tally(plan(result))).toMatchObject({ written: 4, failed: 1 });
    await act(async () => void result.current.retryPlan(["/d/shoot/x.jpg"]));
    expect(sent()).toEqual([items[3]]);
    await act(async () => runs[1].resolve([ok("/d/shoot/x.jpg", 0)]));
    expect(failures(plan(result))).toEqual([]);
    expect(tally(plan(result))).toMatchObject({ total: 5, written: 5, failed: 0 });
  });

  it("Try the failed files again sends every failed file and no cancelled or converted one", async () => {
    const { result, items } = await ranWith((items) => [
      ok(items[0].input, 0),
      broken(items[1].input, 1),
      cancelled(items[2].input, 2),
      broken(items[3].input, 3, "invalid-data"),
      ok(items[4].input, 4),
    ]);
    await act(async () => void result.current.retryPlan());
    expect(sent()).toEqual([items[1], items[3]]);
    await act(async () => runs[1].resolve([ok(items[1].input, 0), broken(items[3].input, 1, "invalid-data")]));
    expect(tally(plan(result))).toMatchObject({ total: 5, written: 3, failed: 1, notStarted: 1 });
  });

  it("a retry refused for its output folder keeps the finished run and reports the refusal", async () => {
    const { result } = await ranWith((items) =>
      items.map((item, index) => (item.input === "/d/shoot/x.jpg" ? broken(item.input, index) : ok(item.input, index))),
    );
    mocks.invoke.mockImplementation((command: string) =>
      command === COMMAND_CONVERT_PLAN
        ? Promise.reject({ kind: "output-folder-missing", message: "", fields: { path: "/gone" } })
        : Promise.resolve(true),
    );
    await act(async () => void (await result.current.retryPlan()));
    expect(result.current.error?.kind).toBe("output-folder-missing");
    expect(plan(result)).toMatchObject({ started: true, finished: true });
    expect(failures(plan(result)).map((failure) => failure.file.path)).toEqual(["/d/shoot/x.jpg"]);
  });

  it("merges a retry back by file when the file's target changed between runs", async () => {
    const { result } = await ranWith((items) =>
      items.map((item, index) => (item.input === "/d/shoot/x.jpg" ? broken(item.input, index, "invalid-data") : ok(item.input, index))),
    );
    act(() => result.current.chooseAnother());
    expect(plan(result).started).toBe(false);
    act(() => result.current.chooseFile("/d/shoot/x.jpg", "webp"));
    await act(async () => void result.current.convertPlan());
    expect(sent()).toEqual([{ input: "/d/shoot/x.jpg", to: "webp" }]);
    await act(async () => runs[1].resolve([ok("/d/shoot/x.jpg", 0)]));
    expect(tally(plan(result))).toMatchObject({ total: 5, written: 5, failed: 0 });
    expect(plan(result).items.find((item) => item.input === "/d/shoot/x.jpg")).toEqual({ input: "/d/shoot/x.jpg", to: "webp" });
  });

  it("a converted file given another format after Choose another format is converted again", async () => {
    const { result } = await ranWith((items) =>
      items.map((item, index) => (item.input === "/d/shoot/x.jpg" ? broken(item.input, index, "invalid-data") : ok(item.input, index))),
    );
    act(() => result.current.chooseAnother());
    act(() => result.current.chooseFile("/d/shoot/a.csv", "json"));
    await act(async () => void result.current.convertPlan());
    expect(sent()).toEqual([
      { input: "/d/shoot/a.csv", to: "json" },
      { input: "/d/shoot/x.jpg", to: plan(result).kinds.jpeg },
    ]);
  });

  it("a ticked set of files is sent with the target set on them together", async () => {
    const result = await opened();
    act(() => result.current.chooseFiles(["/d/shoot/a.csv", "/d/shoot/x.jpg"], "pdf"));
    await act(async () => void result.current.convertPlan());
    expect(sent().filter((item) => item.to === "pdf")).toEqual([
      { input: "/d/shoot/a.csv", to: "pdf" },
      { input: "/d/shoot/x.jpg", to: "pdf" },
    ]);
  });
});

describe("several paths open as one selection plan", () => {
  const SELECTION: FolderPlan = { files: PLAN.files.slice(0, 2) };
  const drop = (paths: string[]) => act(() => mocks.listeners.get("drag-drop")!({ payload: { type: "drop", paths } }));

  it.each([
    ["two files", ["/d/a.csv", "/d/b.csv"]],
    ["a file and a folder", ["/d/a.csv", "/d/shoot"]],
    ["two folders", ["/d/one", "/d/two"]],
  ])("%s ask the engine for one plan without a folder", async (_, paths) => {
    mocks.invoke.mockImplementation((command: string) => Promise.resolve(command === COMMAND_PLAN_FOLDER ? SELECTION : true));
    const { result } = conversion();
    drop(paths);
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_PLAN_FOLDER, { paths });
    expect(plan(result)).toMatchObject({ root: null, plan: SELECTION });
  });

  it("one folder opens as a folder plan", async () => {
    const { result } = conversion();
    drop(["/d/shoot"]);
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_PLAN_FOLDER, { paths: ["/d/shoot"] });
    expect(plan(result).root).toBe("/d/shoot");
  });

  it("one supported file opens on its own without a plan", async () => {
    conversion();
    drop(["/d/a.csv"]);
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_INSPECT_FILE, expect.anything()));
    expect(mocks.invoke).not.toHaveBeenCalledWith(COMMAND_PLAN_FOLDER, expect.anything());
  });
});

describe("Keep subfolders sends the folder to mirror", () => {
  const NESTED: FolderPlan = {
    root: "/d/shoot",
    files: [PLAN.files[0], { path: "/d/shoot/day/b.csv", rel: "day/b.csv", bytes: 10, format: "csv", family: "tabular" }],
  };

  async function nested(saving?: { folder: string; onExisting: "replace" }) {
    mocks.invoke.mockImplementation((command: string, args: { items: PlanItem[] }) => {
      if (command === COMMAND_PLAN_FOLDER) return Promise.resolve(NESTED);
      if (command === COMMAND_CONVERT_PLAN) return new Promise((resolve) => runs.push({ items: args.items, resolve }));
      return Promise.resolve(true);
    });
    const { result } = conversion(saving);
    act(() => result.current.openFolder("/d/shoot"));
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    return result;
  }

  const mirror = () => mocks.invoke.mock.calls.filter(([name]) => name === COMMAND_CONVERT_PLAN).map(([, args]) => args.mirror);

  it("sends the chosen folder's root while Keep subfolders is on, and nothing once it is off", async () => {
    const result = await nested({ folder: "/out", onExisting: "replace" });
    await act(async () => void result.current.convertPlan());
    await act(async () => runs[0].resolve(runs[0].items.map((item, index) => ok(item.input, index))));
    act(() => result.current.changeAgain());
    act(() => result.current.setKeep(false));
    await act(async () => void result.current.convertPlan());
    expect(mirror()).toEqual([{ root: "/d/shoot" }, undefined]);
  });

  it("sends no mirror when results are saved next to the originals", async () => {
    const result = await nested();
    await act(async () => void result.current.convertPlan());
    expect(mirror()).toEqual([undefined]);
  });
});

describe("Replace leaves the other files of the plan alone", () => {
  const kept = (command: string = COMMAND_CONVERT_PLAN) =>
    mocks.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args.extras?.saving?.keep);

  async function replacing() {
    const { result } = conversion({ onExisting: "replace" });
    act(() => result.current.openFolder("/d/shoot"));
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    return result;
  }

  it("names every file that is not converted, skipped by the user or not readable", async () => {
    const result = await replacing();
    act(() => result.current.chooseKind("jpeg", SKIP));
    act(() => result.current.chooseFile("/d/shoot/b.csv", SKIP));
    await act(async () => void result.current.convertPlan());
    expect(sent().map((item) => item.input)).toEqual(["/d/shoot/a.csv", "/d/shoot/c.csv"]);
    expect(kept()).toEqual([["/d/shoot/b.csv", "/d/shoot/x.jpg", "/d/shoot/y.jpg", "/d/shoot/z.heic", "/d/shoot/README"]]);
  });

  it("names the results of the other rows on a retry, and not the older result of the row itself", async () => {
    const result = await replacing();
    act(() => result.current.chooseKind("jpeg", SKIP));
    await act(async () => void result.current.convertPlan());
    const failure: BatchFileOutcome = { index: 1, input: "/d/shoot/b.csv", ok: false, error: { kind: "io", message: "", fields: {} } };
    await act(async () => runs[0].resolve([ok("/d/shoot/a.csv"), failure, ok("/d/shoot/c.csv", 2)]));
    await act(async () => void result.current.retryPlan());
    expect(sent().map((item) => item.input)).toEqual(["/d/shoot/b.csv"]);
    expect(kept()[1]).toEqual(expect.arrayContaining(["/d/shoot/a.csv", "/d/shoot/a.csv.out", "/d/shoot/c.csv.out", "/d/shoot/x.jpg"]));
    expect(kept()[1]).not.toContain("/d/shoot/b.csv");
  });

  it("names the results the plan has just written when the pictures become one PDF", async () => {
    const result = await replacing();
    act(() => result.current.chooseKind("jpeg", "pdf"));
    act(() => result.current.setOnePdf(true));
    await act(async () => void result.current.convertPlan());
    expect(kept()[0]).toContain("/d/shoot/x.jpg");
    await act(async () => runs[0].resolve(runs[0].items.map((item, index) => ok(item.input, index))));
    expect(kept(COMMAND_CONVERT_COMBINED_PDF)).toEqual([
      ["/d/shoot/a.csv", "/d/shoot/b.csv", "/d/shoot/c.csv", "/d/shoot/z.heic", "/d/shoot/README", "/d/shoot/a.csv.out", "/d/shoot/b.csv.out", "/d/shoot/c.csv.out"],
    ]);
  });

  it("still names a row's earlier result after a change that skips the row, until the row is converted again", async () => {
    const result = await replacing();
    act(() => result.current.chooseKind("jpeg", SKIP));
    await act(async () => void result.current.convertPlan());
    await act(async () => runs[0].resolve(runs[0].items.map((item, index) => ok(item.input, index))));
    act(() => result.current.changeAgain());
    act(() => result.current.chooseFile("/d/shoot/a.csv", SKIP));
    await act(async () => void result.current.convertPlan());
    expect(sent().map((item) => item.input)).toEqual(["/d/shoot/b.csv", "/d/shoot/c.csv"]);
    expect(kept()[1]).toContain("/d/shoot/a.csv.out");
    expect(kept()[1]).not.toContain("/d/shoot/b.csv.out");
  });

  it("names no file when an existing file gets a numbered name instead", async () => {
    const result = await opened();
    await act(async () => void result.current.convertPlan());
    expect(kept()).toEqual([undefined]);
  });
});

describe("late batch-file-done flush does not cross into the next plan run", () => {
  beforeEach(() => vi.useFakeTimers({ shouldAdvanceTime: true }));
  afterEach(() => vi.useRealTimers());

  const emit = (outcome: BatchFileOutcome) => act(() => mocks.listeners.get("batch-file-done")!({ payload: outcome }));
  const failing = (input: string, index: number): BatchFileOutcome => ({ index, input, ok: false, error: { kind: "io", message: "", fields: {} } });

  async function finished() {
    const result = await opened();
    act(() => result.current.chooseKind("jpeg", SKIP));
    await act(async () => void result.current.convertPlan());
    const outcomes = [failing("/d/shoot/a.csv", 0), ok("/d/shoot/b.csv", 1), ok("/d/shoot/c.csv", 2)];
    outcomes.forEach(emit);
    await act(async () => runs[0].resolve(outcomes));
    return { result, outcomes };
  }

  const flush = () => act(() => void vi.advanceTimersByTime(300));

  it("a flush after the run finished does not append to its results", async () => {
    const { result, outcomes } = await finished();
    flush();
    expect(plan(result).results).toEqual(outcomes);
  });

  it("a retry started right after the run finished ignores the previous run's queued outcomes", async () => {
    const { result } = await finished();
    act(() => void result.current.retryPlan());
    flush();
    expect(plan(result).results).toEqual([]);
    expect(sent()).toEqual([{ input: "/d/shoot/a.csv", to: "parquet" }]);
  });

  it("the files' outcomes are in place while the pictures are written into one PDF", async () => {
    const result = await opened();
    act(() => {
      result.current.chooseKind("jpeg", "pdf");
      result.current.setOnePdf(true);
    });
    mocks.invoke.mockImplementation((command: string, args: { items: PlanItem[] }) =>
      new Promise((resolve) => {
        if (command === COMMAND_CONVERT_PLAN) runs.push({ items: args.items, resolve });
      }),
    );
    await act(async () => void result.current.convertPlan());
    act(() => mocks.listeners.get("plan-file-started")!({ payload: { operationId: plan(result).operationId, index: 0 } }));
    expect(plan(result).underway).toEqual(["/d/shoot/a.csv"]);
    const outcomes = sent().map((item, index) => ok(item.input, index));
    outcomes.forEach(emit);
    await act(async () => runs[0].resolve(outcomes));
    flush();
    expect(plan(result)).toMatchObject({ finished: false, results: outcomes });
  });

  it("reset discards queued outcomes", async () => {
    const { result } = await finished();
    act(() => result.current.reset());
    flush();
    expect(result.current.phase).toMatchObject({ name: "idle" });
  });
});
