import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { useSettings } from "./useSettings";

type Loaded = Record<string, unknown>;

function startup(saved: Loaded) {
  let resolve!: (value: Loaded) => void;
  const load = new Promise<Loaded>((res) => {
    resolve = res;
  });
  const saveResolvers: (() => void)[] = [];
  mocks.invoke.mockImplementation((command: string) => {
    if (command === COMMAND_LOAD_SETTINGS) return load;
    return new Promise<void>((res) => saveResolvers.push(res));
  });
  const hook = renderHook(() => useSettings());
  const finish = () =>
    act(async () => {
      resolve(saved);
      await load;
    });
  return { hook, finish, saveResolvers };
}

function saves() {
  return mocks.invoke.mock.calls
    .filter(([command]) => command === COMMAND_SAVE_SETTINGS)
    .map(([, args]) => (args as { patch: Loaded }).patch);
}

const SAVED: Loaded = {
  target: "png",
  codec: "gzip",
  zstdLevel: 7,
  rowGroupSize: 5000,
  imageQuality: 40,
  imageLossless: true,
  imageStripMetadata: true,
  pdfPageSize: "a4",
  pdfMarginMm: 12,
  allStringsDefault: true,
  language: "ar",
  theme: "light",
};

beforeEach(() => {
  mocks.invoke.mockReset();
  window.localStorage.clear();
});

afterEach(cleanup);

describe("useSettings changes made while the initial load is pending", () => {
  it("saves once for an untouched startup, with every loaded value", async () => {
    const { finish } = startup(SAVED);
    await finish();
    expect(saves()).toHaveLength(1);
    expect(saves()[0]).toMatchObject({
      target: "png",
      codec: "gzip",
      zstdLevel: 7,
      rowGroupSize: 5000,
      imageQuality: 40,
      imageLossless: true,
      imageStripMetadata: true,
      pdfPageSize: "a4",
      pdfMarginMm: 12,
      allStringsDefault: true,
      columnTypesDefault: "text",
      language: "ar",
      theme: "light",
    });
  });

  const cases: [string, (s: ReturnType<typeof useSettings>) => void, Loaded, Loaded?][] = [
    ["theme", (s) => s.setTheme("dark"), { theme: "dark" }],
    ["language", (s) => s.setLang("fr"), { language: "fr" }],
    ["target", (s) => s.setTarget("bmp"), { target: "bmp" }],
    ["codec", (s) => s.setCodec("zstd"), { codec: "zstd" }],
    ["zstd level", (s) => s.setZstdLevel("3"), { zstdLevel: 3 }],
    ["row group size", (s) => s.setRowGroupSize("2000"), { rowGroupSize: 2000 }],
    ["image quality", (s) => s.setImage((o) => ({ ...o, quality: 55 })), { imageQuality: 55 }],
    ["image lossless", (s) => s.setImage((o) => ({ ...o, lossless: true })), { imageLossless: true }, { imageLossless: false }],
    ["camera and location data", (s) => s.setImage((o) => ({ ...o, stripMetadata: false })), { imageStripMetadata: false }, { imageStripMetadata: true }],
    ["pdf page size", (s) => s.setPdf((o) => ({ ...o, pageSize: "letter" })), { pdfPageSize: "letter" }],
    ["pdf margin", (s) => s.setPdf((o) => ({ ...o, marginMm: 3 })), { pdfMarginMm: 3 }],
    ["column types default", (s) => s.setColumnTypesDefault("guessed"), { columnTypesDefault: "guessed", allStringsDefault: false }],
  ];

  it.each(cases)("keeps a changed %s and loads every other field", async (_name, change, expected, override) => {
    const saved = { ...SAVED, ...override };
    const { hook, finish } = startup(saved);
    act(() => change(hook.result.current));
    await finish();
    expect(saves()).toHaveLength(1);
    const unchanged = Object.keys(saved).filter((key) => !(key in expected));
    for (const key of unchanged) expect(saves()[0][key]).toEqual(saved[key]);
    for (const [key, value] of Object.entries(expected)) expect(saves()[0][key]).toEqual(value);
  });

  it("keeps two changed fields whichever order they were made in", async () => {
    for (const order of [0, 1]) {
      mocks.invoke.mockReset();
      const { hook, finish } = startup(SAVED);
      act(() => {
        const s = hook.result.current;
        if (order === 0) {
          s.setTheme("dark");
          s.setCodec("zstd");
        } else {
          s.setCodec("zstd");
          s.setTheme("dark");
        }
      });
      await finish();
      expect(saves()).toHaveLength(1);
      expect(saves()[0]).toMatchObject({ theme: "dark", codec: "zstd", target: "png", language: "ar" });
      cleanup();
    }
  });

  it("keeps a value set back to the default while loading", async () => {
    const { hook, finish } = startup({ target: "csv" });
    act(() => hook.result.current.setTarget("parquet"));
    await finish();
    expect(saves().at(-1)).toMatchObject({ target: "parquet" });
  });

  it("keeps both loaded and newly saved presets", async () => {
    const preset = { id: "p1", name: "Saved", target: "csv", options: { kind: "tabular", codec: "gzip", zstdLevel: 3, rowGroupSize: 1000 } };
    const { hook, finish } = startup({ presetsVersion: 1, presets: [preset] });
    act(() => {
      hook.result.current.savePreset("Mine");
    });
    await finish();
    expect(hook.result.current.presets.map((p) => p.name)).toEqual(["Saved", "Mine"]);
  });

  it("includes a change made while an earlier save is still in flight", async () => {
    const { hook, finish, saveResolvers } = startup(SAVED);
    await finish();
    act(() => hook.result.current.setTheme("dark"));
    act(() => hook.result.current.setCodec("zstd"));
    expect(saves()).toHaveLength(3);
    expect(saves().at(-1)).toMatchObject({ theme: "dark", codec: "zstd", target: "png" });
    await act(async () => saveResolvers.forEach((r) => r()));
    expect(saves()).toHaveLength(3);
  });
});
