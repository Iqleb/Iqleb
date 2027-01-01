import { act, cleanup, render, renderHook, screen, waitFor } from "@testing-library/react";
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

import { Tooltip } from "../components/controls/Tooltip";
import { COMMAND_CONVERT_FILE, COMMAND_INSPECT_FILE, COMMAND_PLAN_FOLDER, type ConvertOutcome, type DesktopInspection, type SavingArgs } from "../ipc.generated";
import type { ColumnTypesDefault } from "../columnTypes";
import type { Routes } from "../targets";
import { inspection, picture } from "../testing/inspection";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";

const outcome = (outputPath: string): ConvertOutcome => ({
  rows: 2,
  inputBytes: 10,
  outputBytes: 5,
  outputPath,
  verification: "counts",
  durationMs: 12,
});

const csvOnDrop: Routes = { csv: { to: "parquet", updatedAt: 1, onDrop: true } };
let pending: { resolve: (value: ConvertOutcome) => void }[] = [];
let inspected: (path: string) => DesktopInspection;

const converts = () => mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_CONVERT_FILE);
const drop = (...paths: string[]) => act(() => mocks.drop!({ payload: { type: "drop", paths } }));

beforeEach(() => {
  pending = [];
  inspected = () => inspection();
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: { path: string }) => {
    if (command === COMMAND_INSPECT_FILE) return Promise.resolve(inspected(args.path));
    if (command === COMMAND_CONVERT_FILE) return new Promise<ConvertOutcome>((resolve) => pending.push({ resolve }));
    if (command === COMMAND_PLAN_FOLDER) return Promise.resolve({ files: [] });
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

function setup(
  routes: Routes,
  propose: (format: string) => string = (format) => routes[format]?.to ?? "xlsx",
  saving?: SavingArgs,
  columnTypesDefault?: ColumnTypesDefault,
) {
  const view = renderHook(
    ({ target }) =>
      useConversion({
        ...CONVERSION_ARGS,
        target,
        setTarget: (next) => view.rerender({ target: next }),
        propose,
        routes,
        saving,
        columnTypesDefault,
      }),
    { initialProps: { target: "" } },
  );
  return view.result;
}

const ready = (result: { current: ReturnType<typeof useConversion> }, path: string) =>
  waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path }));

it("closes an open tooltip when a file is dragged in, also from a window that stays behind this one", async () => {
  setup({});
  render(<Tooltip label="Settings"><button type="button">gear</button></Tooltip>);
  act(() => screen.getByRole("button").focus());
  await screen.findByText("Settings");
  act(() => mocks.drop!({ payload: { type: "enter", paths: ["/d/orders.csv"] } }));
  expect(screen.queryByText("Settings")).toBeNull();
});

describe("Convert on drop", () => {
  it("converts a dropped file to its remembered target when the switch is on, and the next one once the first has finished", async () => {
    const result = setup(csvOnDrop);
    drop("/d/orders.csv");
    await waitFor(() => expect(converts()).toHaveLength(1));
    expect(converts()[0][1]).toMatchObject({ input: "/d/orders.csv", to: "parquet" });
    await act(async () => pending.shift()!.resolve(outcome("/d/orders.parquet")));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "done" }));
    expect(converts()).toHaveLength(1);
    drop("/d/second.csv");
    await waitFor(() => expect(converts()).toHaveLength(2));
    expect(converts()[1][1]).toMatchObject({ input: "/d/second.csv" });
  });

  it("only opens the file when the switch is off or the kind has no remembered route", async () => {
    for (const routes of [{}, { csv: { to: "parquet", updatedAt: 1 } }, { tsv: csvOnDrop.csv }] as Routes[]) {
      const result = setup(routes, () => "parquet");
      drop("/d/orders.csv");
      await ready(result, "/d/orders.csv");
      expect(converts()).toHaveLength(0);
      cleanup();
    }
  });

  it("never converts a file that was opened another way", async () => {
    const result = setup(csvOnDrop);
    act(() => result.current.openPath("/d/orders.csv"));
    await ready(result, "/d/orders.csv");
    expect(converts()).toHaveLength(0);
  });

  it("never converts without a target", async () => {
    const result = setup(csvOnDrop, () => "");
    drop("/d/orders.csv");
    await ready(result, "/d/orders.csv");
    expect(result.current.phase.name).toBe("ready");
    expect(converts()).toHaveLength(0);
  });

  it("does not convert when the proposed target is not the remembered one", async () => {
    const result = setup(csvOnDrop, () => "xlsx");
    drop("/d/orders.csv");
    await ready(result, "/d/orders.csv");
    expect(converts()).toHaveLength(0);
  });

  it("does not convert a file whose conversion would lose something", async () => {
    inspected = () => inspection({ format: "gif", family: "image", image: { ...picture!, frames: 4 } });
    const result = setup({ gif: { to: "png", updatedAt: 1, onDrop: true } });
    drop("/d/logo.gif");
    await ready(result, "/d/logo.gif");
    expect(converts()).toHaveLength(0);
  });

  it("keeps an existing file when the saved rule is Replace, because nobody saw the plan", async () => {
    setup(csvOnDrop, undefined, { folder: "/out", onExisting: "replace" });
    drop("/d/orders.csv");
    await waitFor(() => expect(converts()).toHaveLength(1));
    expect(converts()[0][1].extras).toEqual({ saving: { folder: "/out", onExisting: "number" } });
  });

  it("opens several dropped files as a plan and starts none of them", async () => {
    const result = setup(csvOnDrop);
    drop("/d/a.csv", "/d/b.csv");
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    expect(result.current.phase).toMatchObject({ started: false });
    expect(converts()).toHaveLength(0);
  });

  it("ignores a drop while a conversion is running, so one run never starts another", async () => {
    const result = setup(csvOnDrop);
    drop("/d/orders.csv");
    await waitFor(() => expect(converts()).toHaveLength(1));
    drop("/d/second.csv");
    await act(async () => {});
    expect(converts()).toHaveLength(1);
    expect(result.current.phase).toMatchObject({ path: "/d/orders.csv" });
  });

  it("does not convert a dropped file that was left for another before it was read", async () => {
    let release: (info: DesktopInspection) => void = () => {};
    inspected = (path) =>
      path === "/d/orders.csv" ? (new Promise((resolve) => (release = resolve)) as unknown as DesktopInspection) : inspection({ format: "tsv" });
    const result = setup(csvOnDrop);
    drop("/d/orders.csv");
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "inspecting" }));
    act(() => result.current.openPath("/d/other.tsv"));
    await ready(result, "/d/other.tsv");
    await act(async () => release(inspection()));
    expect(converts()).toHaveLength(0);
  });

  it("reads a dropped file the way its remembered target asks before it converts", async () => {
    setup({ csv: { to: "tsv", updatedAt: 1, onDrop: true } }, undefined, undefined, "byTarget");
    drop("/d/orders.csv");
    await waitFor(() => expect(converts()).toHaveLength(1));
    expect(converts()[0][1]).toMatchObject({ to: "tsv", dialect: { allStrings: true } });
    await act(async () => {});
    expect(converts()).toHaveLength(1);
  });

  it("does not convert another conversion that is chosen while the dropped file is still being read", async () => {
    let release: (info: DesktopInspection) => void = () => {};
    const result = setup(csvOnDrop);
    act(() => result.current.openPath("/d/first.csv"));
    await ready(result, "/d/first.csv");
    const first = result.current.selectedId;
    act(() => result.current.startNew());
    inspected = () => new Promise((resolve) => (release = resolve)) as unknown as DesktopInspection;
    drop("/d/orders.csv");
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "inspecting" }));
    act(() => result.current.select(first));
    await ready(result, "/d/first.csv");
    await act(async () => release(inspection()));
    expect(converts()).toHaveLength(0);
  });

  it("forgets a dropped file that could not be read, so the same file opened earlier is not converted", async () => {
    const result = setup(csvOnDrop);
    act(() => result.current.openPath("/d/orders.csv"));
    await ready(result, "/d/orders.csv");
    const first = result.current.selectedId;
    act(() => result.current.startNew());
    inspected = () => Promise.reject(new Error("locked")) as unknown as DesktopInspection;
    drop("/d/orders.csv");
    await waitFor(() => expect(result.current.error).not.toBeNull());
    expect(result.current.phase.name).toBe("idle");
    act(() => result.current.select(first));
    await ready(result, "/d/orders.csv");
    await act(async () => {});
    expect(converts()).toHaveLength(0);
  });

  it("does not drop while a dialog is open", async () => {
    const dialog = document.body.appendChild(document.createElement("dialog"));
    dialog.setAttribute("open", "");
    const result = setup(csvOnDrop);
    drop("/d/orders.csv");
    await act(async () => {});
    dialog.remove();
    expect(result.current.phase.name).toBe("idle");
    expect(converts()).toHaveLength(0);
  });
});
