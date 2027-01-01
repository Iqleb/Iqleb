import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { useLayoutEffect } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { COMMAND_CONVERT_FILE, COMMAND_INSPECT_FILE, type ConvertOutcome, type DesktopInspection, type HistoryEntry } from "../ipc.generated";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { inspection } from "../testing/inspection";
import { historyEntry } from "../testing/sessionFixtures";

let read: Partial<DesktopInspection> = {};

const fileInfo = (format: string) =>
  inspection({ format: format as DesktopInspection["format"], rowCount: 2, sheetNames: format === "xlsx" ? ["Q1", "Q2"] : [], fileBytes: 10, ...read });

const outcome = (path: string): ConvertOutcome => ({
  rows: 2,
  inputBytes: 10,
  outputBytes: 5,
  outputPath: path,
  verification: "counts",
  durationMs: 1234,
});

let pending: { resolve: (value: ConvertOutcome) => void; reject: (reason: unknown) => void }[] = [];
let readable = true;

beforeEach(() => {
  pending = [];
  readable = true;
  read = {};
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: { path?: string }) => {
    if (command === COMMAND_INSPECT_FILE) {
      const extension = args.path!.split(".").at(-1)!;
      if (extension === "parquet" && !readable) return Promise.reject("gone");
      return Promise.resolve(fileInfo(extension));
    }
    if (command === COMMAND_CONVERT_FILE)
      return new Promise<ConvertOutcome>((resolve, reject) => pending.push({ resolve, reject }));
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

type Options = Partial<Parameters<typeof useConversion>[0]> & { target: string };

function setup(options: Options = { target: "parquet" }, drawn = (_conversion: ReturnType<typeof useConversion>) => {}) {
  const view = renderHook(
    (props: Options) => {
      const conversion = useConversion({
        ...CONVERSION_ARGS,
        setTarget: (target) => view.rerender({ ...props, target }),
        codec: "zstd",
        ...props,
      });
      useLayoutEffect(() => drawn(conversion));
      return conversion;
    },
    { initialProps: options },
  );
  return view;
}

const convertCalls = () => mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_CONVERT_FILE);
const inspectCalls = () => mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_INSPECT_FILE);

async function finish(result: { current: ReturnType<typeof useConversion> }, path = "/d/book.parquet") {
  await waitFor(() => expect(pending).toHaveLength(1));
  await act(async () => pending.shift()!.resolve(outcome(path)));
  await waitFor(() => expect(result.current.phase).toMatchObject({ name: "done" }));
}

async function convertOnce(result: { current: ReturnType<typeof useConversion> }) {
  act(() => result.current.openPath("/d/book.xlsx"));
  await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
  act(() => void result.current.loadFile("/d/book.xlsx", "Q2"));
  await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", sheet: "Q2" }));
  act(() => void result.current.startConvert());
  await finish(result);
}

describe("done with proof", () => {
  it("carries the engine's check and duration and reads the result back", async () => {
    const { result } = setup();
    await convertOnce(result);
    await waitFor(() => expect(result.current.phase).toMatchObject({ readBack: { format: "parquet" } }));
    expect(result.current.phase).toMatchObject({
      name: "done",
      elapsedMs: 1234,
      sheet: "Q2",
      outcome: { verification: "counts" },
    });
    const read = mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_INSPECT_FILE).at(-1)!;
    expect(read[1]).toMatchObject({ path: "/d/book.parquet" });
  });

  it("records that the result could not be read back", async () => {
    readable = false;
    const { result } = setup();
    await convertOnce(result);
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "done", readBack: null }));
  });

  it.each([
    ["parquet", { codec: "zstd:3" }],
    ["csv", {}],
  ])("keeps the options a file to %s was written with when the settings change", async (target, options) => {
    const { result, rerender } = setup({ target });
    await convertOnce(result);
    rerender({ target, codec: "gzip" });
    expect(result.current.phase).toMatchObject({ name: "done", to: target, options });
  });
});

describe("convert again", () => {
  it("reruns when it is asked for in the moment the result appears", async () => {
    let asked = false;
    const { result } = setup(undefined, (conversion) => {
      if (asked || conversion.phase.name !== "done") return;
      asked = true;
      conversion.convertAgain();
    });
    act(() => result.current.openPath("/d/book.xlsx"));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
    act(() => void result.current.startConvert());
    await waitFor(() => expect(pending).toHaveLength(1));
    await act(async () => pending.shift()!.resolve(outcome("/d/book.parquet")));
    await waitFor(() => expect(convertCalls()).toHaveLength(2));
  });

  it("reruns the same input and options as a new conversion and keeps the finished one", async () => {
    const { result } = setup();
    await convertOnce(result);
    const first = result.current.selectedId;

    act(() => result.current.convertAgain());

    await waitFor(() => expect(convertCalls()).toHaveLength(2));
    expect(result.current.selectedId).not.toBe(first);
    expect(result.current.conversions.map((conversion) => conversion.phase.name)).toEqual(["done", "converting"]);
    const [one, two] = convertCalls().map(([, args]) => args as Record<string, unknown>);
    expect({ ...two, operationId: null }).toEqual({ ...one, operationId: null });
    expect(two).toMatchObject({ input: "/d/book.xlsx", to: "parquet", sheet: "Q2" });
    expect(two.operationId).not.toBe(one.operationId);

    await finish(result, "/d/book (2).parquet");
    expect(result.current.conversions.map((conversion) => conversion.phase.name)).toEqual(["done", "done"]);
    expect(result.current.conversions.map((conversion) => conversion.runIds)).toEqual([[one.operationId], [two.operationId]]);
  });

  it("reads the file anew when the default for column types has changed since", async () => {
    const { result, rerender } = setup({ target: "tsv", columnTypesDefault: "byTarget" });
    act(() => result.current.openPath("/d/book.csv"));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
    act(() => void result.current.startConvert());
    await finish(result, "/d/book.tsv");
    rerender({ target: "tsv", columnTypesDefault: "guessed" });

    act(() => result.current.convertAgain());

    await waitFor(() => expect(convertCalls()).toHaveLength(2));
    await act(async () => {});
    expect(convertCalls().map(([, args]) => (args as { dialect: object }).dialect)).toMatchObject([{ allStrings: true }, { allStrings: false }]);
    expect(result.current.phase).toMatchObject({ name: "converting" });
  });

  it("starts nothing later when another row was chosen before the file was read", async () => {
    const { result, rerender } = setup({ target: "tsv", columnTypesDefault: "byTarget" });
    act(() => result.current.openPath("/d/book.csv"));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
    act(() => void result.current.startConvert());
    await finish(result, "/d/book.tsv");
    rerender({ target: "tsv", columnTypesDefault: "guessed" });
    const first = result.current.selectedId;

    act(() => result.current.convertAgain());
    expect(result.current.phase).toMatchObject({ name: "inspecting" });
    const second = result.current.selectedId;
    act(() => result.current.select(first));
    act(() => result.current.select(second));

    await waitFor(() => expect(inspectCalls().length).toBeGreaterThan(2));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
    await act(async () => {});
    expect(convertCalls()).toHaveLength(1);
  });

  it("starts nothing later when another format was chosen while the columns were read as text", async () => {
    const { result, rerender } = setup({ target: "xlsx" });
    act(() => result.current.openPath("/d/book.csv"));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));

    act(() => result.current.convertAsText());
    rerender({ target: "json" });
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
    await act(async () => {});
    rerender({ target: "xlsx" });
    await act(async () => {});

    expect(convertCalls()).toHaveLength(0);
  });

  it("does nothing when there is nothing finished to run again", () => {
    const { result } = setup();
    act(() => result.current.convertAgain());
    expect(convertCalls()).toHaveLength(0);
    expect(result.current.conversions).toHaveLength(1);
  });
});

const pastEntry = (inputs: string[]): HistoryEntry => historyEntry({
  id: "run-1",
  name: "book.xlsx",
  inputs,
  inputCount: inputs.length,
  outputs: ["/d/book.csv"],
  from: "xlsx",
  to: "csv",
  status: "stopped",
  startedAt: 1,
  finishedAt: 2,
  durationMs: 1,
  inputBytes: null,
  outputBytes: null,
});

describe("convert as text", () => {
  it("reads the columns as text first when it is asked for in the moment the file appears", async () => {
    let asked = false;
    const { result } = setup({ target: "xlsx" }, (conversion) => {
      if (asked || conversion.phase.name !== "ready") return;
      asked = true;
      conversion.convertAsText();
    });
    act(() => result.current.openPath("/d/book.csv"));
    await waitFor(() => expect(convertCalls()).toHaveLength(1));
    expect(convertCalls()[0][1]).toMatchObject({ dialect: { allStrings: true } });
  });
});

describe("convert a past row again", () => {
  it("reruns the past source to its target as a new conversion", async () => {
    const { result } = setup();
    act(() => result.current.openPast(pastEntry(["/d/book.tsv"])));
    const past = result.current.selectedId;

    act(() => result.current.convertPastAgain());

    await waitFor(() => expect(convertCalls()).toHaveLength(1));
    expect(result.current.selectedId).not.toBe(past);
    expect(convertCalls()[0][1]).toMatchObject({ input: "/d/book.tsv", to: "csv" });
    expect(result.current.conversions.map((conversion) => conversion.phase.name)).toEqual(["converting"]);
  });

  it("starts nothing when another conversion is chosen while the source is still being read", async () => {
    const { result } = setup({ target: "csv" });
    act(() => result.current.openPath("/d/other.tsv"));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
    const other = result.current.selectedId;
    act(() => result.current.openPast(pastEntry(["/d/book.xlsx"])));
    act(() => result.current.convertPastAgain());
    expect(result.current.phase).toMatchObject({ name: "inspecting" });

    act(() => result.current.select(other));

    await act(async () => {});
    expect(result.current.phase).toMatchObject({ name: "ready", path: "/d/other.tsv" });
    expect(convertCalls()).toHaveLength(0);
  });

  const choice = (name: string) => ({ name, value: name, line: "Gy\u0151r" });
  it.each<[string, string, string, Partial<DesktopInspection>]>([
    ["a workbook of several sheets", "/d/book.xlsx", "csv", {}],
    ["a text that fits two encodings", "/d/names.tsv", "csv", { textReading: { encodingChoices: [choice("Windows-1252"), choice("Windows-1250")] } as DesktopInspection["textReading"] }],
    ["a video", "/d/clip.mov", "m4a", { family: "video", video: {} as DesktopInspection["video"] }],
  ])("opens %s with the row's format and leaves the start to the person", async (_, source, to, found) => {
    read = found;
    const { result } = setup();
    act(() => result.current.openPast({ ...pastEntry([source]), to }));

    act(() => result.current.convertPastAgain());

    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path: source }));
    await act(async () => {});
    act(() => void result.current.loadFile(source, null));
    await waitFor(() => expect(inspectCalls()).toHaveLength(2));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
    await act(async () => {});
    expect(convertCalls()).toHaveLength(0);

    act(() => void result.current.startConvert());
    await waitFor(() => expect(convertCalls()).toHaveLength(1));
    expect(convertCalls()[0][1]).toMatchObject({ input: source, to });
  });

  it.each([
    ["parquet", "tsv", true],
    ["tsv", "parquet", false],
  ])("with %s in the window, reads a row to %s once, with that format's column types", async (target, to, allStrings) => {
    const { result } = setup({ target, columnTypesDefault: "byTarget" });
    act(() => result.current.openPast({ ...pastEntry(["/d/book.csv"]), to }));

    act(() => result.current.convertPastAgain());

    await waitFor(() => expect(convertCalls()).toHaveLength(1));
    await act(async () => {});
    expect(convertCalls()[0][1]).toMatchObject({ to, dialect: { allStrings } });
    expect(inspectCalls()).toHaveLength(1);
    expect(result.current.phase).toMatchObject({ name: "converting" });
  });

  it("starts nothing for a sound that was written in its own format, whose option the row does not keep", async () => {
    read = { family: "audio" };
    const { result } = setup();
    act(() => result.current.openPast({ ...pastEntry(["/d/song.flac"]), to: "flac" }));

    act(() => result.current.convertPastAgain());

    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path: "/d/song.flac" }));
    await act(async () => {});
    expect(convertCalls()).toHaveLength(0);
  });

  it("keeps the row's format where the route remembers another one", async () => {
    const { result } = setup({ target: "parquet", propose: () => "json" });
    act(() => result.current.openPast(pastEntry(["/d/book.tsv"])));

    act(() => result.current.convertPastAgain());

    await waitFor(() => expect(convertCalls()).toHaveLength(1));
    expect(convertCalls()[0][1]).toMatchObject({ to: "csv" });
  });

  it("does not go back to an earlier file when the source is gone", async () => {
    const { result } = setup();
    for (const path of ["/d/a.xlsx", "/d/b.xlsx"]) {
      act(() => result.current.openPath(path));
      await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path }));
    }
    act(() => result.current.openPast(pastEntry(["/d/gone.parquet"])));
    readable = false;

    act(() => result.current.convertPastAgain());

    await waitFor(() => expect(result.current.error).not.toBeNull());
    expect(result.current.phase).toEqual({ name: "idle" });
    expect(result.current.notOpened).toBeNull();
  });

  it("ends in the usual error and starts nothing when the source is gone", async () => {
    const { result } = setup();
    act(() => result.current.openPast({ ...pastEntry(["/d/gone.parquet"]), to: "csv" }));
    readable = false;

    act(() => result.current.convertPastAgain());

    await waitFor(() => expect(result.current.error).not.toBeNull());
    expect(result.current.phase).toEqual({ name: "idle" });
    expect(convertCalls()).toHaveLength(0);
  });

  it("waits while another conversion runs", async () => {
    const { result } = setup();
    act(() => result.current.openPath("/d/book.xlsx"));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready" }));
    act(() => void result.current.startConvert());
    await waitFor(() => expect(pending).toHaveLength(1));
    act(() => result.current.openPast(pastEntry(["/d/other.xlsx"])));
    expect(result.current.waitFor).not.toBeNull();
    const inspections = mocks.invoke.mock.calls.length;

    act(() => result.current.convertPastAgain());

    expect(result.current.phase).toMatchObject({ name: "past" });
    expect(result.current.conversions).toHaveLength(2);
    expect(mocks.invoke.mock.calls.length).toBe(inspections);
  });

  it("does nothing when the past row has no source", () => {
    const { result } = setup();
    act(() => result.current.openPast(pastEntry([])));
    act(() => result.current.convertPastAgain());
    expect(convertCalls()).toHaveLength(0);
    expect(result.current.phase).toMatchObject({ name: "past" });
  });
});
