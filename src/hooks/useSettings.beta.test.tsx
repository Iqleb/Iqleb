import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { useSettings } from "./useSettings";

function load(settings: Record<string, unknown>) {
  mocks.invoke.mockImplementation((command: string) =>
    command === COMMAND_LOAD_SETTINGS ? Promise.resolve(settings) : Promise.resolve(undefined),
  );
}

const saves = () => mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_SAVE_SETTINGS);

beforeEach(() => {
  mocks.invoke.mockReset();
  window.localStorage.clear();
});

afterEach(cleanup);

describe("useSettings beta notices", () => {
  it("hydrates the routes already seen and ignores non-string entries", async () => {
    load({ betaNoticesSeen: ["csv>parquet", 7, null] });
    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.betaNoticesSeen).toEqual(["csv>parquet"]);
  });

  it("starts with nothing seen when the setting is absent or not a list", async () => {
    load({ betaNoticesSeen: "csv>parquet" });
    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.betaNoticesSeen).toEqual([]);
  });

  it("records each route once and saves it through the settings patch", async () => {
    load({});
    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(result.current.loaded).toBe(true));
    mocks.invoke.mockClear();
    act(() => result.current.markBetaSeen(["csv>parquet", "csv>parquet"]));
    act(() => result.current.markBetaSeen(["csv>parquet", "tsv>parquet"]));
    expect(result.current.betaNoticesSeen).toEqual(["csv>parquet", "tsv>parquet"]);
    await waitFor(() => expect(saves().length).toBeGreaterThan(0));
    expect(saves().at(-1)![1].patch.betaNoticesSeen).toEqual(["csv>parquet", "tsv>parquet"]);
  });
});
