import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { useSettings } from "./useSettings";

const patches = () =>
  mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_SAVE_SETTINGS).map(([, args]) => args.patch);
const widthPatches = () => patches().filter((patch) => "listWidth" in patch || "panelWidth" in patch);

function start(settings: Record<string, unknown>) {
  mocks.invoke.mockImplementation((command: string) =>
    command === COMMAND_LOAD_SETTINGS ? Promise.resolve(settings) : Promise.resolve(undefined),
  );
  const frames: { loaded: boolean; list: number; panel: number }[] = [];
  const hook = renderHook(() => {
    const settings = useSettings();
    frames.push({ loaded: settings.loaded, ...settings.islandWidths });
    return settings;
  });
  return { result: hook.result, frames };
}

async function loaded(settings: Record<string, unknown>) {
  const started = start(settings);
  await waitFor(() => expect(started.result.current.loaded).toBe(true));
  return started;
}

beforeEach(() => mocks.invoke.mockReset());
afterEach(cleanup);

describe("useSettings island widths", () => {
  it("starts from 240 and 380 when the file holds neither width", async () => {
    const { result } = await loaded({ target: "json" });
    expect(result.current.islandWidths).toEqual({ list: 240, panel: 380 });
  });

  it("paints the stored widths on the first frame after the settings are read", async () => {
    const { frames } = await loaded({ listWidth: 300, panelWidth: 420 });
    expect(frames.find((frame) => frame.loaded)).toEqual({ loaded: true, list: 300, panel: 420 });
    expect(frames.filter((frame) => frame.loaded).every((frame) => frame.list === 300 && frame.panel === 420)).toBe(true);
  });

  it.each([[20], [9999], ["x"], [null], [-240], [159], [441]])("paints 240px for a stored listWidth of %j", async (stored) => {
    const { result } = await loaded({ listWidth: stored, panelWidth: 420 });
    expect(result.current.islandWidths).toEqual({ list: 240, panel: 420 });
  });

  it.each([[20], [9999], ["x"], [279], [601]])("paints 380px for a stored panelWidth of %j", async (stored) => {
    const { result } = await loaded({ listWidth: 300, panelWidth: stored });
    expect(result.current.islandWidths).toEqual({ list: 300, panel: 380 });
  });

  it("sends one patch that holds only the changed width", async () => {
    const { result } = await loaded({});
    await waitFor(() => expect(patches().length).toBeGreaterThan(0));
    await act(async () => {});
    mocks.invoke.mockClear();
    await act(async () => result.current.setIslandWidth("list", 300, true));
    expect(result.current.islandWidths).toEqual({ list: 300, panel: 380 });
    await act(async () => result.current.setIslandWidth("panel", 420, true));
    expect(result.current.islandWidths).toEqual({ list: 300, panel: 420 });
    expect(patches()).toEqual([{ listWidth: 300 }, { panelWidth: 420 }]);
  });

  it("draws a width that is not kept and writes nothing", async () => {
    const { result } = await loaded({});
    await waitFor(() => expect(patches().length).toBeGreaterThan(0));
    mocks.invoke.mockClear();
    act(() => result.current.setIslandWidth("list", 310, false));
    act(() => result.current.setIslandWidth("list", 320, false));
    expect(result.current.islandWidths.list).toBe(320);
    expect(patches()).toEqual([]);
  });

  it("leaves the widths out of the patch that saves the other settings", async () => {
    const { result } = await loaded({ listWidth: 300 });
    act(() => result.current.setTheme("dark"));
    await waitFor(() => expect(patches().at(-1)).toMatchObject({ theme: "dark" }));
    expect(widthPatches()).toEqual([]);
  });

  it("keeps a width set while the settings were still being read", async () => {
    let answer: (settings: Record<string, unknown>) => void = () => {};
    mocks.invoke.mockImplementation((command: string) =>
      command === COMMAND_LOAD_SETTINGS ? new Promise((resolve) => (answer = resolve)) : Promise.resolve(undefined),
    );
    const { result } = renderHook(() => useSettings());
    act(() => result.current.setIslandWidth("list", 200, true));
    await act(async () => answer({ listWidth: 300, panelWidth: 420 }));
    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.islandWidths).toEqual({ list: 200, panel: 420 });
  });
});
