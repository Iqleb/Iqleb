import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { takeLaunchResult, unreadSource } from "./launchResult";

const host = window as unknown as { __TAURI_INTERNALS__?: object };

beforeEach(() => {
  mocks.invoke.mockReset();
  host.__TAURI_INTERNALS__ = {};
});

afterEach(() => {
  delete host.__TAURI_INTERNALS__;
});

describe("takeLaunchResult", () => {
  it("returns the result the desktop host hands out", async () => {
    const result = { input: "C:/data/a.json", outcome: null, error: null };
    mocks.invoke.mockResolvedValue(result);

    expect(await takeLaunchResult()).toEqual(result);
    expect(mocks.invoke.mock.calls).toEqual([["take_launch_result"]]);
  });

  it("has no result without one, after a refusal and outside the desktop host", async () => {
    mocks.invoke.mockResolvedValueOnce(null).mockRejectedValueOnce(new Error("no"));
    expect(await takeLaunchResult()).toBeNull();
    expect(await takeLaunchResult()).toBeNull();
    delete host.__TAURI_INTERNALS__;
    expect(await takeLaunchResult()).toBeNull();
    expect(mocks.invoke).toHaveBeenCalledTimes(2);
  });
});

describe("unreadSource", () => {
  it("keeps the format and the row count of a source that is gone", () => {
    expect(unreadSource("C:/data/a.json", 7)).toMatchObject({ format: "json", family: "tabular", rowCount: 7 });
  });
});
