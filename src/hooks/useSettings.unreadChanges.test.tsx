import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { parsePresets, PRESET_NAME_MAX } from "../presets";
import { useSettings } from "./useSettings";

type Loaded = Record<string, unknown>;

const preset = (id: string, name: string) => ({ id, name, target: "csv", options: { kind: "tabular", codec: "gzip", zstdLevel: 3, rowGroupSize: 1000 } });
const STORED: Loaded = {
  shortcuts: { open: "Control+K", convert: "Control+J" },
  routes: { csv: { to: "json", updatedAt: 1 }, xlsx: { to: "csv", updatedAt: 2 } },
  presetsVersion: 1,
  presets: [preset("p1", "Daily"), preset("p2", "daily (2)")],
};

function hook(...answers: (Loaded | null)[]) {
  mocks.invoke.mockImplementation((command: string) => {
    if (command !== COMMAND_LOAD_SETTINGS) return Promise.resolve(undefined);
    return Promise.resolve(answers.length > 1 ? answers.shift()! : answers[0]);
  });
  return renderHook(() => useSettings());
}

const settle = () => act(async () => {});

async function change(edit: () => void) {
  act(edit);
  await settle();
}

const calls = (name: string) => mocks.invoke.mock.calls.filter(([command]) => command === name);
const lastSave = () => (calls(COMMAND_SAVE_SETTINGS).at(-1)?.[1] as { patch: Loaded } | undefined)?.patch;

beforeEach(() => {
  mocks.invoke.mockReset();
  window.localStorage.clear();
});

afterEach(cleanup);

describe("changes made while the settings file is unread", () => {
  it("keeps a new preset beside a stored one of the same name through the next start", async () => {
    const { result } = hook(null, STORED);
    await settle();
    await change(() => {
      result.current.savePreset("Daily");
    });
    const names = ["Daily", "daily (2)", "Daily (3)"];
    expect(result.current.presets.map((p) => p.name)).toEqual(names);
    const next = parsePresets(lastSave()!);
    expect([next.presets.map((p) => p.name), next.dropped]).toEqual([names, 0]);
  });

  it("keeps the new name of a long preset within the limit", async () => {
    const long = "x".repeat(PRESET_NAME_MAX);
    const { result } = hook(null, { ...STORED, presets: [preset("p1", long)] });
    await settle();
    await change(() => {
      result.current.savePreset(long);
    });
    expect(result.current.presets[1].name).toBe(`${"x".repeat(PRESET_NAME_MAX - 4)} (2)`);
  });

  it("does not cut an emoji in two when it shortens a name", async () => {
    const long = `${"x".repeat(PRESET_NAME_MAX - 5)}\u{1F600}abc`;
    const { result } = hook(null, { ...STORED, presets: [preset("p1", long)] });
    await settle();
    await change(() => {
      result.current.savePreset(long);
    });
    expect(result.current.presets[1].name).toBe(`${"x".repeat(PRESET_NAME_MAX - 5)} (2)`);
  });

  it("saves a change made before the first answer without a second change", async () => {
    const { result } = hook(null, STORED);
    act(() => result.current.setTheme("dark"));
    await settle();
    expect(calls(COMMAND_LOAD_SETTINGS)).toHaveLength(2);
    expect(lastSave()).toMatchObject({ theme: "dark", shortcuts: STORED.shortcuts });
  });

  it("reads once more only and saves no setting, when the file stays unread after such a change", async () => {
    const { result } = hook(null);
    act(() => result.current.setTheme("dark"));
    await settle();
    expect(calls(COMMAND_LOAD_SETTINGS)).toHaveLength(2);
    expect(calls(COMMAND_SAVE_SETTINGS)).toHaveLength(1);
    expect(lastSave()).toEqual({});
  });

  it("does not bring back one shortcut that was reset", async () => {
    const { result } = hook(null, STORED);
    await settle();
    await change(() => result.current.setShortcut("open", undefined));
    expect(lastSave()?.shortcuts).toEqual({ convert: "Control+J" });
  });

  it("does not bring back any shortcut after all were reset", async () => {
    const { result } = hook(null, STORED);
    await settle();
    await change(() => result.current.resetShortcuts());
    expect(lastSave()?.shortcuts).toEqual({});
  });

  it("does not bring back a remembered route that was removed", async () => {
    const { result } = hook(null, STORED);
    await settle();
    await change(() => result.current.removeRoute("csv"));
    expect(Object.keys(lastSave()?.routes as Loaded)).toEqual(["xlsx"]);
  });
});
