import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { PRESETS_VERSION } from "../presets";
import { useSettings } from "./useSettings";

const v1Preset = {
  id: "v1",
  name: "Old parquet",
  target: "parquet",
  options: { kind: "tabular", codec: "zstd", zstdLevel: 5, rowGroupSize: 2048 },
};

function load(settings: Record<string, unknown>) {
  mocks.invoke.mockImplementation((command: string) =>
    command === COMMAND_LOAD_SETTINGS ? Promise.resolve(settings) : Promise.resolve(undefined),
  );
  return renderHook(() => useSettings());
}

const lastPatch = () =>
  mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_SAVE_SETTINGS).at(-1)![1].patch;

beforeEach(() => {
  mocks.invoke.mockReset();
  window.localStorage.clear();
});

afterEach(cleanup);

describe("useSettings preset import default", () => {
  it("saves the Text/Auto default with a tabular preset and restores it", async () => {
    const { result } = load({ target: "parquet", allStringsDefault: true });
    await waitFor(() => expect(result.current.loaded).toBe(true));
    let id = "";
    act(() => {
      const saved = result.current.savePreset("Text parquet");
      if ("id" in saved) id = saved.id;
    });
    expect(lastPatch().presetsVersion).toBe(PRESETS_VERSION);
    expect(lastPatch().presets[0]).toMatchObject({ name: "Text parquet", allStringsDefault: true, columnTypesDefault: "text" });

    act(() => result.current.setColumnTypesDefault("guessed"));
    act(() => {
      expect(result.current.choosePreset(id, ["parquet"])).toMatchObject({ ok: true, columnTypesDefault: "text" });
    });
    expect(result.current.columnTypesDefault).toBe("text");
    expect(lastPatch()).toMatchObject({ columnTypesDefault: "text", allStringsDefault: true });
  });

  it("saves the import default chosen after loading, not the loaded one", async () => {
    const { result } = load({ target: "parquet", allStringsDefault: false });
    await waitFor(() => expect(result.current.loaded).toBe(true));
    act(() => result.current.setColumnTypesDefault("text"));
    act(() => {
      result.current.savePreset("Chosen");
    });
    expect(lastPatch().presets[0]).toMatchObject({ name: "Chosen", columnTypesDefault: "text" });
  });

  it("does not store the import default with an image preset", async () => {
    const { result } = load({ target: "png", allStringsDefault: true });
    await waitFor(() => expect(result.current.loaded).toBe(true));
    act(() => {
      result.current.savePreset("Pictures");
    });
    expect(lastPatch().presets[0]).not.toHaveProperty("allStringsDefault");
    expect(lastPatch().presets[0]).not.toHaveProperty("columnTypesDefault");
  });

  it("applies a version 1 preset without touching the import default and keeps its record", async () => {
    const { result } = load({ allStringsDefault: true, presetsVersion: 1, presets: [v1Preset] });
    await waitFor(() => expect(result.current.loaded).toBe(true));
    act(() => {
      expect(result.current.choosePreset("v1", ["parquet"])).not.toHaveProperty("columnTypesDefault");
    });
    expect(result.current.columnTypesDefault).toBe("text");
    expect(result.current.codec).toBe("zstd");
    expect(lastPatch().presets).toEqual([v1Preset]);
  });
});
