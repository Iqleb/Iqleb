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
  type ColumnTypeArg,
  type ConvertOutcome,
  type DesktopInspection,
  type DialectArgs,
  type UiType,
} from "../ipc.generated";
import type { ColumnTypesDefault } from "../columnTypes";
import { inspection } from "../testing/inspection";
import { columns } from "../testing/tableViews";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";

type InspectArgs = { path: string; sheet?: string; dialect: DialectArgs; columnTypes?: ColumnTypeArg[] };
type ConvertArgs = { dialect: DialectArgs; extras?: { columnTypes?: ColumnTypeArg[] } };

const GUESS: Record<string, UiType> = { id: "integer", qty: "integer", when: "date" };
const UI: Record<string, UiType> = { text: "string", int64: "integer", float64: "float", boolean: "boolean", date32: "date", timestamp: "timestamp" };
let names: string[] = [];
let held: ((info: DesktopInspection) => void)[] | null = null;
let converting: ((outcome: ConvertOutcome) => void)[] = [];
let refuse: ((args: InspectArgs) => unknown) | null = null;

const table = (args: InspectArgs) =>
  inspection({
    format: args.path.endsWith(".parquet") ? "parquet" : args.path.endsWith(".fwf") ? "fwf" : "csv",
    columns: columns(
      ...names.map((name): [string, UiType] => {
        const declared = args.columnTypes?.find((column) => column.name === name);
        return [name, declared ? UI[declared.readAs] : args.dialect.allStrings ? "string" : (GUESS[name] ?? "string")];
      }),
    ),
    sample: [names.map(() => "1")],
    sheetNames: args.path.endsWith(".xlsx") ? ["First", "Second"] : [],
  });

const inspects = () => mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_INSPECT_FILE).map(([, args]) => args as InspectArgs);
const converts = () => mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_CONVERT_FILE).map(([, args]) => args as ConvertArgs);
const last = () => inspects().at(-1)!;

beforeEach(() => {
  names = ["id", "qty", "when"];
  held = null;
  converting = [];
  refuse = null;
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: InspectArgs) => {
    if (command === COMMAND_INSPECT_FILE) {
      const refusal = refuse?.(args);
      if (refusal) return Promise.reject(refusal);
      if (held) return new Promise<DesktopInspection>((resolve) => held!.push((info) => resolve(info)));
      return Promise.resolve(table(args));
    }
    if (command === COMMAND_CONVERT_FILE) return new Promise<ConvertOutcome>((resolve) => converting.push(resolve));
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

function setup(columnTypesDefault?: ColumnTypesDefault) {
  const view = renderHook(
    ({ target }) =>
      useConversion({
        ...CONVERSION_ARGS,
        target,
        setTarget: (next) => view.rerender({ target: next }),
        propose: () => "parquet",
        columnTypesDefault,
      }),
    { initialProps: { target: "parquet" } },
  );
  return view.result;
}

type Hook = { current: ReturnType<typeof useConversion> };

const ready = (result: Hook, path: string) => waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path }));

async function open(result: Hook, path = "/d/orders.csv") {
  act(() => result.current.openPath(path));
  await ready(result, path);
}

async function choose(result: Hook, name: string, readAs: ColumnTypeArg["readAs"]) {
  const before = inspects().length;
  act(() => result.current.setColumnType(name, readAs));
  await waitFor(() => expect(inspects().length).toBeGreaterThan(before));
  await ready(result, "/d/orders.csv");
}

const shownTypes = (result: Hook) =>
  result.current.phase.name === "ready" ? result.current.phase.info.columns.map((column) => column.type) : [];

describe("choosing a column's type", () => {
  it("remembers the guessed types of the undeclared reading", async () => {
    const result = setup();
    await open(result);
    expect(result.current.columnTypes).toEqual([]);
    expect(result.current.guessedTypes).toEqual([
      { name: "id", type: "integer" },
      { name: "qty", type: "integer" },
      { name: "when", type: "date" },
    ]);
    expect("columnTypes" in inspects()[0]).toBe(false);
  });

  it("re-reads the file with exactly the hand-set list and shows the engine's answer", async () => {
    const result = setup();
    await open(result);
    await choose(result, "id", "text");
    expect(last().columnTypes).toEqual([{ name: "id", readAs: "text" }]);
    expect(last().dialect.allStrings).toBeFalsy();
    expect(shownTypes(result)).toEqual(["string", "integer", "date"]);
    await choose(result, "when", "timestamp");
    expect(last().columnTypes).toEqual([
      { name: "id", readAs: "text" },
      { name: "when", readAs: "timestamp" },
    ]);
    expect(result.current.columnTypes).toEqual(last().columnTypes);
    expect(result.current.columnTypesTouched).toBe(true);
    expect(result.current.guessedTypes![0]).toEqual({ name: "id", type: "integer" });
  });

  it("drops a column returned to its detected type, and sends no list once none is left", async () => {
    const result = setup();
    await open(result);
    await choose(result, "id", "text");
    await choose(result, "qty", "float64");
    await choose(result, "id", "int64");
    expect(last().columnTypes).toEqual([{ name: "qty", readAs: "float64" }]);
    await choose(result, "qty", "int64");
    expect("columnTypes" in last()).toBe(false);
    expect(result.current.columnTypes).toEqual([]);
  });

  it("reads nothing again when the choice is the type the column already has", async () => {
    const result = setup();
    await open(result);
    const before = inspects().length;
    act(() => result.current.setColumnType("id", "int64"));
    act(() => result.current.setColumnType("nowhere", "text"));
    expect(inspects()).toHaveLength(before);
    expect(result.current.columnTypes).toEqual([]);
  });

  it("sets two headers the engine renamed apart independently, by their reported names", async () => {
    names = ["amount", "amount_1"];
    const result = setup();
    await open(result);
    await choose(result, "amount_1", "date32");
    expect(last().columnTypes).toEqual([{ name: "amount_1", readAs: "date32" }]);
    expect(shownTypes(result)).toEqual(["string", "date"]);
    await choose(result, "amount", "int64");
    expect(last().columnTypes).toEqual([
      { name: "amount_1", readAs: "date32" },
      { name: "amount", readAs: "int64" },
    ]);
    expect(shownTypes(result)).toEqual(["integer", "date"]);
  });

  it("drops a choice the engine refuses for a column that is not there and reads again", async () => {
    const result = setup();
    await open(result);
    refuse = (args) =>
      args.columnTypes?.some((column) => column.name === "qty")
        ? { kind: "read-failed", message: "column 'qty' is not in the file", fields: { column: "qty" } }
        : null;
    act(() => result.current.setColumnType("qty", "text"));
    await waitFor(() => expect(result.current.columnTypes).toEqual([]));
    await ready(result, "/d/orders.csv");
    expect("columnTypes" in last()).toBe(false);
    expect(result.current.error).toBeNull();
  });
});

describe("every column as text with one column set by hand", () => {
  it("asks for the hand-set type and names every other column as text", async () => {
    const result = setup();
    await open(result);
    act(() => result.current.setAllTypes(true));
    await waitFor(() => expect(last().dialect.allStrings).toBe(true));
    await ready(result, "/d/orders.csv");
    expect("columnTypes" in last()).toBe(false);
    await choose(result, "qty", "int64");
    expect(last().dialect.allStrings).toBeFalsy();
    expect(last().columnTypes).toEqual([
      { name: "qty", readAs: "int64" },
      { name: "id", readAs: "text" },
      { name: "when", readAs: "text" },
    ]);
    expect(result.current.columnTypes).toEqual([{ name: "qty", readAs: "int64" }]);
    expect(result.current.dialect.allStrings).toBe(true);
    expect(shownTypes(result)).toEqual(["string", "integer", "string"]);
    await choose(result, "qty", "text");
    expect(last().dialect.allStrings).toBe(true);
    expect("columnTypes" in last()).toBe(false);
  });

  it("fetches the guessed types once, without a list, and ignores them after another reading", async () => {
    const result = setup("text");
    await open(result);
    await waitFor(() => expect(shownTypes(result)).toEqual(["string", "string", "string"]));
    expect(result.current.guessedTypes).toBeNull();
    const before = inspects().length;
    await act(() => result.current.guessTypes());
    expect(inspects()).toHaveLength(before + 1);
    expect(last().dialect.allStrings).toBeFalsy();
    expect(result.current.guessedTypes![2]).toEqual({ name: "when", type: "date" });
    expect(shownTypes(result)).toEqual(["string", "string", "string"]);
    await act(() => result.current.guessTypes());
    expect(inspects()).toHaveLength(before + 1);
  });
});

describe("the all-columns choices", () => {
  it("clear every per-column choice and set the mode", async () => {
    const result = setup();
    await open(result);
    await choose(result, "id", "text");
    act(() => result.current.setAllTypes(true));
    await waitFor(() => expect(last().dialect.allStrings).toBe(true));
    await ready(result, "/d/orders.csv");
    expect(result.current.columnTypes).toEqual([]);
    expect("columnTypes" in last()).toBe(false);
    await choose(result, "id", "date32");
    act(() => result.current.setAllTypes(false));
    await waitFor(() => expect(result.current.columnTypes).toEqual([]));
    await ready(result, "/d/orders.csv");
    expect(last().dialect.allStrings).toBeFalsy();
    expect("columnTypes" in last()).toBe(false);
    expect(result.current.dialect.allStrings).toBe(false);
  });

  it("are cleared by the plain box of the Text options when it changes the mode", async () => {
    const result = setup();
    await open(result);
    await choose(result, "id", "date32");
    act(() => result.current.applyDialect({ ...result.current.dialect, allStrings: true }));
    await waitFor(() => expect(last().dialect.allStrings).toBe(true));
    await ready(result, "/d/orders.csv");
    expect(result.current.columnTypes).toEqual([]);
    expect("columnTypes" in last()).toBe(false);
  });

  it("clear a hand-set column even when the mode stays the same", async () => {
    const result = setup();
    await open(result);
    await choose(result, "id", "text");
    act(() => result.current.setAllTypes(false));
    await waitFor(() => expect(result.current.columnTypes).toEqual([]));
    expect("columnTypes" in last()).toBe(false);
  });
});

describe("what clears or prunes the choices", () => {
  it("clears them when another file opens", async () => {
    const result = setup();
    await open(result);
    await choose(result, "id", "text");
    await open(result, "/d/other.csv");
    expect(result.current.columnTypes).toEqual([]);
    expect("columnTypes" in last()).toBe(false);
  });

  it("clears them when the sheet changes", async () => {
    const result = setup();
    await open(result);
    await choose(result, "id", "text");
    await act(() => result.current.loadFile("/d/orders.csv", "Second"));
    expect(result.current.columnTypes).toEqual([]);
    expect("columnTypes" in last()).toBe(false);
  });

  it.each([
    ["the separator", { delimiter: ";" }],
    ["the first-line choice", { noHeader: true }],
    ["the fixed widths", { fixedWidths: "4,8" }],
  ])("clears them when %s changes", async (_, change) => {
    const result = setup();
    await open(result);
    await choose(result, "id", "text");
    const before = inspects().length;
    act(() => result.current.applyDialect({ ...result.current.dialect, ...change }));
    await waitFor(() => expect(inspects().length).toBeGreaterThan(before));
    await ready(result, "/d/orders.csv");
    expect(result.current.columnTypes).toEqual([]);
    expect("columnTypes" in last()).toBe(false);
  });

  it("keeps them when the encoding or the quote changes, and drops only the entries naming a column that is gone", async () => {
    const result = setup();
    await open(result);
    await choose(result, "id", "text");
    await choose(result, "when", "text");
    act(() => result.current.applyDialect({ ...result.current.dialect, quote: "'" }));
    await waitFor(() => expect(last().dialect.quote).toBe("'"));
    await ready(result, "/d/orders.csv");
    expect(inspects().filter((args) => args.dialect.quote === "'" && args.columnTypes).at(-1)!.columnTypes).toHaveLength(2);
    names = ["id", "qty"];
    act(() => result.current.applyDialect({ ...result.current.dialect, encoding: "windows-1256" }));
    await waitFor(() => expect(last().dialect.encoding).toBe("windows-1256"));
    await ready(result, "/d/orders.csv");
    expect(result.current.columnTypes).toEqual([{ name: "id", readAs: "text" }]);
  });

  it("reads the detected types again after the quote changes, so a column returned to its detected type leaves the list", async () => {
    const result = setup();
    await open(result);
    await choose(result, "id", "text");
    act(() => result.current.applyDialect({ ...result.current.dialect, quote: "'" }));
    await waitFor(() => expect(inspects().some((args) => args.dialect.quote === "'" && args.columnTypes)).toBe(true));
    await ready(result, "/d/orders.csv");
    await waitFor(() => expect(result.current.guessedTypes![0]).toEqual({ name: "id", type: "integer" }));
    expect(last().dialect.quote).toBe("'");
    expect("columnTypes" in last()).toBe(false);
    expect(shownTypes(result)).toEqual(["string", "integer", "date"]);
    await choose(result, "id", "int64");
    expect(result.current.columnTypes).toEqual([]);
    expect("columnTypes" in last()).toBe(false);
  });

  it("ignores a re-read that returns after a newer choice", async () => {
    const result = setup();
    await open(result);
    held = [];
    act(() => result.current.setColumnType("id", "text"));
    act(() => result.current.setColumnType("qty", "float64"));
    await waitFor(() => expect(held).toHaveLength(2));
    const [first, second] = held!;
    const [firstArgs, secondArgs] = inspects().slice(-2);
    await act(async () => second(table(secondArgs)));
    await ready(result, "/d/orders.csv");
    expect(shownTypes(result)).toEqual(["string", "float", "date"]);
    await act(async () => first(table(firstArgs)));
    expect(shownTypes(result)).toEqual(["string", "float", "date"]);
    expect(result.current.columnTypes).toEqual([
      { name: "id", readAs: "text" },
      { name: "qty", readAs: "float64" },
    ]);
  });
});

describe("converting with chosen types", () => {
  it("sends the same list in extras.columnTypes, snapshotted when Convert starts", async () => {
    const result = setup();
    await open(result);
    await choose(result, "id", "text");
    await choose(result, "when", "timestamp");
    const sent = last().columnTypes;
    act(() => void result.current.startConvert());
    await waitFor(() => expect(converts()).toHaveLength(1));
    expect(converts()[0].extras?.columnTypes).toEqual(sent);
    expect(converts()[0].dialect.allStrings).toBeFalsy();
    act(() => result.current.setColumnType("id", "int64"));
    expect(converts()).toHaveLength(1);
    expect(converts()[0].extras?.columnTypes).toEqual(sent);
  });

  it("sends no list when no column is set by hand", async () => {
    const result = setup();
    await open(result);
    act(() => void result.current.startConvert());
    await waitFor(() => expect(converts()).toHaveLength(1));
    expect(converts()[0].extras?.columnTypes).toBeUndefined();
  });

  it("names every other column as text when every column is read as text", async () => {
    const result = setup();
    await open(result);
    act(() => result.current.setAllTypes(true));
    await waitFor(() => expect(last().dialect.allStrings).toBe(true));
    await ready(result, "/d/orders.csv");
    await choose(result, "qty", "int64");
    act(() => void result.current.startConvert());
    await waitFor(() => expect(converts()).toHaveLength(1));
    expect(converts()[0].dialect.allStrings).toBeFalsy();
    expect(converts()[0].extras?.columnTypes).toEqual([
      { name: "qty", readAs: "int64" },
      { name: "id", readAs: "text" },
      { name: "when", readAs: "text" },
    ]);
  });

  it("keeps the list for Change and convert again", async () => {
    const result = setup();
    await open(result);
    await choose(result, "id", "text");
    act(() => void result.current.startConvert());
    await waitFor(() => expect(converting).toHaveLength(1));
    await act(async () => converting[0]({ rows: 1, inputBytes: 1, outputBytes: 1, outputPath: "/d/orders.parquet", verification: "counts", durationMs: 1 }));
    await waitFor(() => expect(result.current.phase.name).toBe("done"));
    act(() => result.current.convertAgain());
    await waitFor(() => expect(converts()).toHaveLength(2));
    expect(result.current.columnTypes).toEqual([{ name: "id", readAs: "text" }]);
    expect(converts()[1].extras?.columnTypes).toEqual([{ name: "id", readAs: "text" }]);
  });
});
