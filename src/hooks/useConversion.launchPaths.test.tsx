import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  takeLaunchPaths: vi.fn(),
  listen: vi.fn(),
  listeners: new Map<string, () => void>(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: mocks.listen }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));
vi.mock("../launchPaths", () => ({ takeLaunchPaths: mocks.takeLaunchPaths }));

import { COMMAND_CONVERT_FILE, EVENT_LAUNCH_PATHS_CHANGED, type DesktopInspection } from "../ipc.generated";
import type { Routes } from "../targets";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { deferred } from "../testing/deferred";
import { inspection } from "../testing/inspection";

const fileInfo: DesktopInspection = inspection({
  rowCount: 10,
  statsScope: { source: "scan", rows: 10, complete: true },
});

function renderConversion(settingsLoaded = true) {
  return renderHook(
    (props) =>
      useConversion({
        ...CONVERSION_ARGS,
        target: "parquet",
        setTarget: vi.fn(),
        settingsLoaded: props.settingsLoaded,
        routes: props.routes,
      }),
    { initialProps: { settingsLoaded } as { settingsLoaded: boolean; routes?: Routes } },
  );
}

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockResolvedValue(fileInfo);
  mocks.takeLaunchPaths.mockReset();
  mocks.takeLaunchPaths.mockResolvedValue([]);
  mocks.listeners.clear();
  mocks.listen.mockReset();
  mocks.listen.mockImplementation((event: string, handler: () => void) => {
    mocks.listeners.set(event, handler);
    return Promise.resolve(() => {});
  });
});

afterEach(cleanup);

describe("useConversion launch paths", () => {
  it("opens the one file the app was started with", async () => {
    mocks.takeLaunchPaths.mockResolvedValue(["C:/data/report.csv"]);
    const { result } = renderConversion();

    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    expect(result.current.phase).toMatchObject({ path: "C:/data/report.csv" });
    expect(result.current.launchedEmpty).toBe(false);
    expect(mocks.invoke).toHaveBeenCalledTimes(1);
    expect(mocks.invoke.mock.calls[0]).toMatchObject(["inspect_file", { path: "C:/data/report.csv" }]);
  });

  it("opens one plan from several launch paths", async () => {
    const paths = ["C:/data/a.csv", "C:/data/b.csv"];
    const plan = { files: paths.map((path) => ({ path, rel: path.slice(8), bytes: 1, format: "csv", family: "tabular" })) };
    mocks.takeLaunchPaths.mockResolvedValue(paths);
    mocks.invoke.mockResolvedValue(plan);
    const { result } = renderConversion();

    await waitFor(() => expect(result.current.phase.name).toBe("plan"));

    expect(result.current.phase).toMatchObject({ root: null, plan, started: false });
    expect(mocks.invoke.mock.calls).toEqual([["plan_folder", { paths }]]);
  });

  it.each(["fwf", "dat"])("asks for the layout of a .%s file it was started with", async (extension) => {
    const path = `C:/data/ledger.${extension}`;
    mocks.takeLaunchPaths.mockResolvedValue([path]);
    mocks.invoke.mockResolvedValue(["file"]);
    const { result } = renderConversion();

    await waitFor(() => expect(result.current.phase).toEqual({ name: "unread", path, sheet: null, firstRead: "proposes" }));
    expect(mocks.invoke.mock.calls).toEqual([["path_kinds", { paths: [path] }]]);
  });

  it.each(["fwf", "dat"])("opens a folder whose name ends in .%s as a folder", async (extension) => {
    const path = `C:/data/2026.${extension}`;
    mocks.takeLaunchPaths.mockResolvedValue([path]);
    mocks.invoke.mockImplementation((command: string) => Promise.resolve(command === "path_kinds" ? ["folder"] : { root: path, files: [] }));
    const { result } = renderConversion();

    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "plan", root: path }));
  });

  it("stays idle when the app was started without a path", async () => {
    const { result } = renderConversion();

    await waitFor(() => expect(mocks.takeLaunchPaths).toHaveBeenCalled());
    await act(async () => {});

    expect(result.current.phase.name).toBe("idle");
    expect(result.current.launchedEmpty).toBe(true);
    expect(mocks.invoke).not.toHaveBeenCalled();
  });

  it("asks for the launch paths once, however often the hook renders", async () => {
    mocks.takeLaunchPaths.mockResolvedValue(["C:/data/report.csv"]);
    const { result, rerender } = renderConversion();

    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    rerender({ settingsLoaded: true });
    act(() => result.current.reset());
    rerender({ settingsLoaded: true });
    await act(async () => {});

    expect(mocks.takeLaunchPaths).toHaveBeenCalledTimes(1);
    expect(result.current.phase.name).toBe("idle");
  });

  it("waits for the saved settings before opening a launch path", async () => {
    mocks.takeLaunchPaths.mockResolvedValue(["C:/data/report.csv"]);
    const { result, rerender } = renderConversion(false);

    await waitFor(() => expect(mocks.takeLaunchPaths).toHaveBeenCalled());
    await act(async () => {});
    expect(mocks.invoke).not.toHaveBeenCalled();

    rerender({ settingsLoaded: true });
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
  });

  it("offers a folder the formats remembered in the settings, which are read after the start", async () => {
    const plan = { root: "C:/data", files: [{ path: "C:/data/a.csv", rel: "a.csv", bytes: 1, format: "csv", family: "tabular" }] };
    mocks.takeLaunchPaths.mockResolvedValue(["C:/data"]);
    mocks.invoke.mockResolvedValue(plan);
    const { result, rerender } = renderConversion(false);
    await waitFor(() => expect(mocks.takeLaunchPaths).toHaveBeenCalled());
    await act(async () => {});

    rerender({ settingsLoaded: true, routes: { csv: { to: "json", updatedAt: 1 } } });
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    expect(result.current.phase).toMatchObject({ kinds: { csv: "json" } });
  });
});

async function handOver(paths: string[]) {
  mocks.takeLaunchPaths.mockResolvedValue(paths);
  await act(async () => mocks.listeners.get(EVENT_LAUNCH_PATHS_CHANGED)!());
}

async function runningApp(routes?: Routes) {
  const view = renderConversion();
  view.rerender({ settingsLoaded: true, routes });
  await waitFor(() => expect(view.result.current.launchedEmpty).toBe(true));
  return view.result;
}

describe("useConversion files handed over by the system", () => {
  it("listens before it first asks, so no handed file is missed", async () => {
    const listening = deferred<() => void>();
    mocks.listen.mockImplementation((event: string) => (event === EVENT_LAUNCH_PATHS_CHANGED ? listening.promise : Promise.resolve(() => {})));
    renderConversion();
    await act(async () => {});
    expect(mocks.takeLaunchPaths).not.toHaveBeenCalled();

    await act(async () => listening.resolve(() => {}));

    expect(mocks.takeLaunchPaths).toHaveBeenCalledTimes(1);
  });

  it("still opens what it was started with when it cannot listen", async () => {
    mocks.listen.mockImplementation((event: string) => (event === EVENT_LAUNCH_PATHS_CHANGED ? Promise.reject("listen denied") : Promise.resolve(() => {})));
    mocks.takeLaunchPaths.mockResolvedValue(["/Users/dana/orders.csv"]);
    const { result } = renderConversion();

    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path: "/Users/dana/orders.csv" }));
  });

  it("opens a file handed over while the app runs, without converting it on drop", async () => {
    const result = await runningApp({ csv: { to: "parquet", updatedAt: 1, onDrop: true } });

    await handOver(["/Users/dana/orders.csv"]);

    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path: "/Users/dana/orders.csv" }));
    await act(async () => {});
    expect(mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_CONVERT_FILE)).toEqual([]);
  });

  it("opens a handed file in a new conversion while one runs", async () => {
    const result = await runningApp();
    act(() => result.current.openPath("/Users/dana/orders.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    mocks.invoke.mockImplementation((command: string) => (command === COMMAND_CONVERT_FILE ? new Promise(() => {}) : Promise.resolve(fileInfo)));
    await act(async () => void result.current.startConvert());
    await waitFor(() => expect(result.current.phase.name).toBe("converting"));

    await handOver(["/Users/dana/other.csv"]);

    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path: "/Users/dana/other.csv" }));
    expect(result.current.conversions.map((conversion) => conversion.phase.name)).toContain("converting");
    expect(result.current.conversions).toHaveLength(2);
  });

  it("opens a handed file behind an open dialog", async () => {
    const result = await runningApp();
    const dialog = document.body.appendChild(document.createElement("dialog"));
    dialog.setAttribute("open", "");

    await handOver(["/Users/dana/orders.csv"]);
    dialog.remove();

    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path: "/Users/dana/orders.csv" }));
  });

  it("does nothing when nothing was handed over", async () => {
    const result = await runningApp();

    await handOver([]);

    expect(result.current.phase.name).toBe("idle");
    expect(mocks.invoke).not.toHaveBeenCalled();
  });
});
