import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { takeLaunchPaths } from "./launchPaths";

const host = window as unknown as { __TAURI_INTERNALS__?: object };

beforeEach(() => {
  mocks.invoke.mockReset();
  host.__TAURI_INTERNALS__ = {};
});

afterEach(() => {
  delete host.__TAURI_INTERNALS__;
});

describe("takeLaunchPaths", () => {
  it("returns the paths the desktop host hands out", async () => {
    mocks.invoke.mockResolvedValue(["C:/data/report.csv", "C:/data/batch"]);

    expect(await takeLaunchPaths()).toEqual(["C:/data/report.csv", "C:/data/batch"]);
    expect(mocks.invoke.mock.calls).toEqual([["take_launch_paths"]]);
  });

  it("has no paths and makes no call outside the desktop host", async () => {
    delete host.__TAURI_INTERNALS__;

    expect(await takeLaunchPaths()).toEqual([]);
    expect(mocks.invoke).not.toHaveBeenCalled();
  });

  it("has no paths when the host answers with anything but a list", async () => {
    for (const answer of [null, undefined, "C:/data/report.csv", { paths: [] }]) {
      mocks.invoke.mockResolvedValue(answer);
      expect(await takeLaunchPaths()).toEqual([]);
    }
  });

  it("has no paths when the command fails", async () => {
    mocks.invoke.mockRejectedValue({ kind: "internal", message: "no state", fields: {} });

    expect(await takeLaunchPaths()).toEqual([]);
  });
});
