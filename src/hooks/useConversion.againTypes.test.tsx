import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import type { ColumnTypesDefault } from "../columnTypes";
import {
  COMMAND_CONVERT_FILE,
  COMMAND_INSPECT_FILE,
  type ColumnTypeArg,
  type ConvertOutcome,
  type DialectArgs,
  type HistoryEntry,
  type InputFormat,
} from "../ipc.generated";
import { inspection } from "../testing/inspection";
import { columns } from "../testing/tableViews";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { historyEntry } from "../testing/sessionFixtures";

type InspectArgs = { path: string; dialect: DialectArgs };
type ConvertArgs = { input: string; to: string; dialect: DialectArgs; extras?: { columnTypes?: ColumnTypeArg[] } };

let formats: Record<string, InputFormat> = {};
let converting: ((outcome: ConvertOutcome) => void)[] = [];

const extension = (path: string) => path.slice(path.lastIndexOf(".") + 1);
const inspects = () => mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_INSPECT_FILE).map(([, args]) => args as InspectArgs);
const converts = () => mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_CONVERT_FILE).map(([, args]) => args as ConvertArgs);

beforeEach(() => {
  formats = {};
  converting = [];
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: InspectArgs) => {
    if (command === COMMAND_INSPECT_FILE)
      return Promise.resolve(
        inspection({ format: formats[args.path] ?? (extension(args.path) as InputFormat), columns: columns(["id", args.dialect.allStrings ? "string" : "integer"]) }),
      );
    if (command === COMMAND_CONVERT_FILE) return new Promise<ConvertOutcome>((resolve) => converting.push(resolve));
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

function setup(target: string, columnTypesDefault: ColumnTypesDefault = "byTarget") {
  const view = renderHook(
    (props: { target: string; columnTypesDefault: ColumnTypesDefault }) =>
      useConversion({
        ...CONVERSION_ARGS,
        target: props.target,
        setTarget: (next) => view.rerender({ ...current(), target: next }),
        columnTypesDefault: props.columnTypesDefault,
      }),
    { initialProps: { target, columnTypesDefault } },
  );
  let props = { target, columnTypesDefault };
  const current = () => props;
  const rerender = view.rerender;
  view.rerender = (next) => {
    props = next!;
    rerender(next);
  };
  return { result: view.result, change: (next: Partial<typeof props>) => act(() => view.rerender({ ...props, ...next })) };
}

type Hook = ReturnType<typeof setup>["result"];

const pastEntry = (input: string, to: string): HistoryEntry => historyEntry({
  id: "run-1",
  name: input.slice(3),
  inputs: [input],
  outputs: [],
  from: extension(input),
  to,
  status: "stopped",
  startedAt: 1,
  finishedAt: 2,
  durationMs: 1,
  inputBytes: null,
  outputBytes: null,
});

const settle = () => act(async () => void (await new Promise((resolve) => setTimeout(resolve, 20))));

async function pastAgain(result: Hook, input: string, to: string) {
  act(() => result.current.openPast(pastEntry(input, to)));
  act(() => result.current.convertPastAgain());
  await waitFor(() => expect(converts().length).toBeGreaterThan(0));
  await settle();
}

async function convertOnce(result: Hook, path: string) {
  await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path }));
  act(() => void result.current.startConvert());
  await finish(result);
}

async function finish(result: Hook) {
  await waitFor(() => expect(converting).toHaveLength(1));
  await act(async () =>
    converting.shift()!({ rows: 1, inputBytes: 1, outputBytes: 1, outputPath: "/d/out.parquet", verification: "counts", durationMs: 1 }),
  );
  await waitFor(() => expect(result.current.phase).toMatchObject({ name: "done" }));
}

describe("the column types of a past row converted again", () => {
  for (const source of ["/d/a.csv", "/d/a.tsv"]) {
    for (const [shown, to, allStrings] of [
      ["parquet", source.endsWith("csv") ? "tsv" : "csv", true],
      ["csv", "parquet", false],
      ["tsv", "xlsx", false],
      ["parquet", "xlsx", false],
      ["csv", "psv", true],
    ] as const) {
      it(`follow the row's own target: ${source} to ${to} while ${shown} is shown`, async () => {
        const { result } = setup(shown);
        await pastAgain(result, source, to);
        expect(converts()).toHaveLength(1);
        expect(converts()[0]).toMatchObject({ input: source, to });
        expect(Boolean(converts()[0].dialect.allStrings)).toBe(allStrings);
        expect(inspects().map((args) => Boolean(args.dialect.allStrings))).toEqual([allStrings]);
        expect(result.current.phase).toMatchObject({ name: "converting", path: source });
      });
    }
  }

  it("follow a fixed setting whatever the targets are", async () => {
    const { result } = setup("csv", "text");
    await pastAgain(result, "/d/a.csv", "parquet");
    expect(converts()).toHaveLength(1);
    expect(converts()[0].dialect.allStrings).toBe(true);
    expect(result.current.phase).toMatchObject({ name: "converting" });
  });

  it("are left alone for a source whose types are never guessed", async () => {
    for (const [shown, to] of [["parquet", "csv"], ["csv", "parquet"]]) {
      mocks.invoke.mockClear();
      const { result } = setup(shown);
      await pastAgain(result, "/d/book.xlsx", to);
      expect(converts()).toHaveLength(1);
      expect(converts()[0]).toMatchObject({ input: "/d/book.xlsx", to });
      expect(converts()[0].dialect.allStrings).toBeFalsy();
      expect(inspects()).toHaveLength(1);
      expect(result.current.phase).toMatchObject({ name: "converting" });
    }
  });

  it("wait for the reading that fits when the file is not what its name says", async () => {
    formats["/d/a.csv"] = "xlsx";
    const { result } = setup("parquet");
    await pastAgain(result, "/d/a.csv", "csv");
    expect(converts()).toHaveLength(1);
    expect(converts()[0].dialect.allStrings).toBeFalsy();
    expect(result.current.phase).toMatchObject({ name: "converting" });
  });
});

describe("the column types of a finished conversion run again", () => {
  it("keep what the user set by hand, whatever the target's default is", async () => {
    const { result } = setup("parquet");
    act(() => result.current.openPath("/d/a.csv"));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
    act(() => result.current.setColumnType("id", "text"));
    await waitFor(() => expect(inspects()).toHaveLength(2));
    await convertOnce(result, "/d/a.csv");
    act(() => result.current.convertAgain());
    await waitFor(() => expect(converts()).toHaveLength(2));
    await settle();
    expect(converts()).toHaveLength(2);
    expect(converts()[1].extras?.columnTypes).toEqual([{ name: "id", readAs: "text" }]);
    expect(result.current.phase).toMatchObject({ name: "converting" });
  });

  it("keep every column as text when the user chose that for a typed target", async () => {
    const { result } = setup("parquet");
    act(() => result.current.openPath("/d/a.csv"));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
    act(() => result.current.setAllTypes(true));
    await waitFor(() => expect(inspects()).toHaveLength(2));
    await convertOnce(result, "/d/a.csv");
    act(() => result.current.convertAgain());
    await waitFor(() => expect(converts()).toHaveLength(2));
    await settle();
    expect(converts()).toHaveLength(2);
    expect(converts()[1].dialect.allStrings).toBe(true);
    expect(result.current.phase).toMatchObject({ name: "converting" });
  });

  it("are read again first when the setting changed since", async () => {
    const { result, change } = setup("parquet");
    act(() => result.current.openPath("/d/a.csv"));
    await convertOnce(result, "/d/a.csv");
    change({ columnTypesDefault: "text" });
    act(() => result.current.convertAgain());
    await waitFor(() => expect(converts()).toHaveLength(2));
    await settle();
    expect(converts()).toHaveLength(2);
    expect(converts()[1].dialect.allStrings).toBe(true);
    expect(result.current.phase).toMatchObject({ name: "converting" });
  });
});
