import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { useSettings } from "./useSettings";

type Loaded = Record<string, unknown>;

const PRESET = { id: "p1", name: "Saved", target: "csv", options: { kind: "tabular", codec: "gzip", zstdLevel: 3, rowGroupSize: 1000 } };
const STORED: Loaded = {
  language: "ar",
  theme: "light",
  shortcuts: { open: "Control+K" },
  saveTo: "/out",
  ifExists: "number",
  recentFolders: ["/out", "/older"],
  presetsVersion: 1,
  presets: [PRESET],
};
const KEPT = {
  language: "ar",
  shortcuts: { open: "Control+K" },
  saveTo: "/out",
  recentFolders: ["/out", "/older"],
  presets: [expect.objectContaining({ id: "p1", name: "Saved" })],
};

async function start(...answers: (Loaded | null | Error)[]) {
  mocks.invoke.mockImplementation((command: string) => {
    if (command !== COMMAND_LOAD_SETTINGS) return Promise.resolve(undefined);
    const answer = answers.length > 1 ? answers.shift()! : answers[0];
    return answer instanceof Error ? Promise.reject(answer) : Promise.resolve(answer);
  });
  const hook = renderHook(() => useSettings());
  await act(async () => {});
  return hook;
}

async function change(act_: () => void) {
  act(act_);
  await act(async () => {});
}

const calls = (name: string) => mocks.invoke.mock.calls.filter(([command]) => command === name);
const saves = () => calls(COMMAND_SAVE_SETTINGS).map(([, args]) => (args as { patch: Loaded }).patch);

beforeEach(() => {
  mocks.invoke.mockReset();
  window.localStorage.clear();
});

afterEach(cleanup);

describe("useSettings after a start that could not read the settings file", () => {
  it("saves nothing before a change", async () => {
    const hook = await start(null);
    expect(hook.result.current.loaded).toBe(true);
    expect(saves()).toEqual([]);
  });

  it.each([
    ["an empty answer", null],
    ["a failed call", new Error("unread")],
  ])("reads again before it saves a theme change, after %s", async (_name, first) => {
    const hook = await start(first, STORED);
    await change(() => hook.result.current.setTheme("dark"));
    expect(saves()).toHaveLength(1);
    expect(saves()[0]).toMatchObject({ ...KEPT, theme: "dark" });
  });

  it("asks for a save without any setting while the file stays unread, and reads again at the next change", async () => {
    const hook = await start(null, null, STORED);
    await change(() => hook.result.current.setTheme("dark"));
    expect(saves()).toEqual([{}]);
    await change(() => hook.result.current.setCodec("zstd"));
    expect(saves()).toHaveLength(2);
    expect(saves()[1]).toMatchObject({ ...KEPT, theme: "dark", codec: "zstd" });
  });

  it("says after every change that the settings are not saved, also after the notice was dismissed", async () => {
    const refusal = { kind: "app-file-failed", message: "x", fields: { path: "/config/settings.json" } };
    mocks.invoke.mockImplementation((command: string) => (command === COMMAND_SAVE_SETTINGS ? Promise.reject(refusal) : Promise.resolve(null)));
    const hook = renderHook(() => useSettings());
    await act(async () => {});
    expect(hook.result.current.saveFailed).toBeNull();
    for (const theme of ["dark", "light"] as const) {
      await change(() => hook.result.current.setTheme(theme));
      expect(hook.result.current.saveFailed, theme).toEqual(refusal);
      act(() => hook.result.current.dismissSaveFailed());
      expect(hook.result.current.saveFailed).toBeNull();
    }
  });

  it("keeps two quick changes and adds no stored entry twice", async () => {
    const hook = await start(null, STORED);
    act(() => hook.result.current.setTheme("dark"));
    act(() => {
      hook.result.current.savePreset("Mine");
    });
    await act(async () => {});
    expect(saves().at(-1)).toMatchObject({ theme: "dark", language: "ar", saveTo: "/out" });
    expect(hook.result.current.presets.map((p) => p.name)).toEqual(["Saved", "Mine"]);
  });

  it("keeps the stored folder when another saving choice changed", async () => {
    const hook = await start(null, STORED);
    await change(() => hook.result.current.setSaving({ ...hook.result.current.saving, ifExists: "replace" }));
    expect(saves().at(-1)).toMatchObject({ saveTo: "/out", ifExists: "replace", recentFolders: ["/out", "/older"] });
  });

  it("keeps the stored recent folders after every folder chosen before the read", async () => {
    const hook = await start(null, STORED);
    await change(() => hook.result.current.setSaving({ saveTo: "/new", ifExists: "number", recentFolders: ["/new", "/earlier"] }));
    expect(saves().at(-1)).toMatchObject({ saveTo: "/new", recentFolders: ["/new", "/earlier", "/out", "/older"] });
  });

  it("neither saves nor reads again when an answer cannot be applied", async () => {
    const broken = { ...STORED, presets: [{ ...PRESET, options: { ...PRESET.options, zstdLevel: { toString: 1, valueOf: 1 } } }] };
    const hook = await start(broken, broken, {});
    await change(() => hook.result.current.setTheme("dark"));
    expect(calls(COMMAND_LOAD_SETTINGS)).toHaveLength(1);
    expect(saves()).toEqual([]);
  });

  it("saves on a first start with no settings file, reading once", async () => {
    const hook = await start({});
    await change(() => hook.result.current.setTheme("dark"));
    expect(saves().at(-1)).toMatchObject({ theme: "dark", presets: [], saveTo: null });
    expect(calls(COMMAND_LOAD_SETTINGS)).toHaveLength(1);
  });

  it("saves over a damaged file that was moved aside, and names the copy", async () => {
    const hook = await start({ settingsKeptAside: "/config/settings.json.corrupt" });
    await change(() => hook.result.current.setTheme("dark"));
    expect(saves().at(-1)).toMatchObject({ theme: "dark" });
    expect(hook.result.current.keptAside).toBe("/config/settings.json.corrupt");
    expect(calls(COMMAND_LOAD_SETTINGS)).toHaveLength(1);
  });
});
