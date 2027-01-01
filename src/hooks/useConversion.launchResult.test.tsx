import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), takeLaunchResult: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));
vi.mock("../launchResult", async (original) => ({
  ...(await original<typeof import("../launchResult")>()),
  takeLaunchResult: mocks.takeLaunchResult,
}));

import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { inspection } from "../testing/inspection";
import { useConversion } from "./useConversion";

const input = "C:/data/api.json";
const info = inspection({ format: "json", rowCount: 1 });
const outcome = {
  rows: 1,
  inputBytes: 10,
  outputBytes: 20,
  outputPath: "C:/data/api.xlsx",
  notes: ["1 other member of the top-level JSON object was not converted ('version')."],
  noteDetails: [{ kind: "jsonMembersLeftOut", count: 1 }],
  durationMs: 5,
};
const error = { kind: "open-failed", message: "no app", fields: { path: outcome.outputPath, detail: "no app", detailTag: "foreign" } };
const setTarget = vi.fn();

const render = (settingsLoaded = true) =>
  renderHook((props) => useConversion({ ...CONVERSION_ARGS, target: "parquet", setTarget, ...props }), {
    initialProps: { settingsLoaded },
  });

beforeEach(() => {
  setTarget.mockReset();
  mocks.invoke.mockReset().mockResolvedValue(info);
  mocks.takeLaunchResult.mockReset().mockResolvedValue(null);
});

afterEach(cleanup);

describe("useConversion launch result", () => {
  it.each([null, error])("shows the finished conversion with the error %o", async (failure) => {
    mocks.takeLaunchResult.mockResolvedValue({ input, outcome, error: failure });
    const { result } = render();

    await waitFor(() => expect(result.current.phase.name).toBe("done"));

    expect(result.current.phase).toMatchObject({ path: input, info, to: "xlsx", outcome });
    expect(result.current.launchedEmpty).toBe(false);
    expect(result.current.error).toEqual(failure);
    expect(mocks.invoke.mock.calls.map(([command]) => command)).toEqual(["inspect_file"]);
  });

  it("still shows what was left out when the source can no longer be read", async () => {
    mocks.invoke.mockRejectedValue({ kind: "io", message: "gone", fields: {} });
    mocks.takeLaunchResult.mockResolvedValue({ input, outcome, error: null });
    const { result } = render();

    await waitFor(() => expect(result.current.phase.name).toBe("done"));

    expect(result.current.phase).toMatchObject({ outcome, info: { format: "json", rowCount: 1 } });
  });

  it("opens the source and keeps the reason of a conversion that failed", async () => {
    mocks.takeLaunchResult.mockResolvedValue({ input, outcome: null, error });
    const { result } = render();

    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    expect(result.current.phase).toMatchObject({ path: input });
    expect(result.current.error).toEqual(error);
    expect(setTarget).toHaveBeenLastCalledWith("xlsx");
  });

  it("waits for the settings and starts idle without a result", async () => {
    mocks.takeLaunchResult.mockResolvedValue({ input, outcome, error: null });
    const { result, rerender } = render(false);
    await act(async () => {});
    expect(result.current.phase.name).toBe("idle");
    rerender({ settingsLoaded: true });
    await waitFor(() => expect(result.current.phase.name).toBe("done"));

    mocks.takeLaunchResult.mockResolvedValue(null);
    const idle = render();
    await act(async () => {});
    expect(idle.result.current.phase.name).toBe("idle");
  });
});
