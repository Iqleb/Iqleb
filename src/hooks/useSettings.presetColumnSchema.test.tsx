import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { PRESETS_VERSION, type PresetColumnSchema } from "../presets";
import { useSettings } from "./useSettings";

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

describe("useSettings preset columnSchema", () => {
  it("saves columnSchema on tabular targets, omits when empty or non-tabular, and returns it on apply", async () => {
    const { result } = load({ target: "parquet", columnTypesDefault: "guessed" });
    await waitFor(() => expect(result.current.loaded).toBe(true));
    const schema: PresetColumnSchema = { version: 1, columns: { qty: "int64", day: "date32" } };
    let typedId = "";
    let emptyId = "";
    act(() => {
      const saved = result.current.savePreset("Typed", schema);
      if ("id" in saved) typedId = saved.id;
    });
    expect(lastPatch().presetsVersion).toBe(PRESETS_VERSION);
    expect(lastPatch().presets[0]).toMatchObject({ name: "Typed", columnSchema: schema });

    act(() => {
      const saved = result.current.savePreset("Empty", { version: 1, columns: {} });
      if ("id" in saved) emptyId = saved.id;
    });
    expect(lastPatch().presets[1]).not.toHaveProperty("columnSchema");

    act(() => result.current.setTarget("png"));
    act(() => {
      result.current.savePreset("Image", schema);
    });
    expect(lastPatch().presets[2]).not.toHaveProperty("columnSchema");

    act(() => {
      expect(result.current.choosePreset(typedId, ["parquet"])).toMatchObject({
        ok: true,
        target: "parquet",
        columnSchema: schema,
      });
    });
    act(() => {
      expect(result.current.choosePreset(emptyId, ["parquet"])).not.toHaveProperty("columnSchema");
    });
  });

  it("saves columnSchema and columnTypesDefault when target is csv", async () => {
    const { result } = load({ target: "csv", columnTypesDefault: "text" });
    await waitFor(() => expect(result.current.loaded).toBe(true));
    const schema: PresetColumnSchema = { version: 1, columns: { qty: "int64" } };
    act(() => {
      result.current.savePreset("ToCsv", schema);
    });
    expect(lastPatch().presets[0]).toMatchObject({
      name: "ToCsv",
      target: "csv",
      columnTypesDefault: "text",
      allStringsDefault: true,
      columnSchema: schema,
    });
  });

  it("loads v1 and v2 presets cleanly without columnSchema", async () => {
    const v2 = {
      id: "v2",
      name: "V2",
      target: "parquet",
      options: { kind: "tabular", codec: "snappy", zstdLevel: 3, rowGroupSize: 122880 },
      allStringsDefault: false,
      columnTypesDefault: "guessed",
    };
    const { result } = load({ presetsVersion: 2, presets: [v2] });
    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.presetsDropped).toBe(0);
    act(() => {
      expect(result.current.choosePreset("v2", ["parquet"])).not.toHaveProperty("columnSchema");
    });
  });
});
