import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { KEYMAP, resolveKeymap } from "../keymap";
import { useSettings } from "./useSettings";

const lastPatch = () =>
  mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_SAVE_SETTINGS).at(-1)?.[1].patch;

async function loaded(settings: Record<string, unknown>) {
  mocks.invoke.mockImplementation((command: string) =>
    command === COMMAND_LOAD_SETTINGS ? Promise.resolve(settings) : Promise.resolve(undefined),
  );
  const hook = renderHook(() => useSettings());
  await waitFor(() => expect(hook.result.current.loaded).toBe(true));
  return hook.result;
}

beforeEach(() => mocks.invoke.mockReset());
afterEach(cleanup);

describe("useSettings shortcuts", () => {
  it("loads a settings file written before shortcuts could be edited", async () => {
    const result = await loaded({ target: "json", codec: "zstd" });
    expect(result.current.shortcuts).toEqual({});
    expect(resolveKeymap(result.current.shortcuts)).toEqual(KEYMAP);
    expect(result.current.codec).toBe("zstd");
  });

  it("keeps the shortcuts a settings file already held and drops what is not a chord or off", async () => {
    const result = await loaded({ shortcuts: { open: "Control+K", help: null, convert: 7, settings: ["x"] } });
    expect(result.current.shortcuts).toEqual({ open: "Control+K", help: null });
    expect(resolveKeymap(result.current.shortcuts)).toMatchObject({ open: "Control+K", help: null, convert: KEYMAP.convert });
  });

  it("ignores a shortcuts value that is not a table", async () => {
    for (const shortcuts of [null, "Control+K", 3]) {
      const result = await loaded({ shortcuts });
      expect(result.current.shortcuts).toEqual({});
      cleanup();
    }
  });

  it("applies a new chord at once, saves it and reads it back after a restart", async () => {
    const result = await loaded({});
    act(() => result.current.setShortcut("open", "Control+K"));
    expect(resolveKeymap(result.current.shortcuts).open).toBe("Control+K");
    await waitFor(() => expect(lastPatch().shortcuts).toEqual({ open: "Control+K" }));
    const saved = lastPatch();
    cleanup();
    const again = await loaded(saved);
    expect(again.current.shortcuts).toEqual({ open: "Control+K" });
  });

  it("saves a shortcut turned off as null and one reset as absent", async () => {
    const result = await loaded({ shortcuts: { open: "Control+K" } });
    act(() => result.current.setShortcut("help", null));
    await waitFor(() => expect(lastPatch().shortcuts).toEqual({ open: "Control+K", help: null }));
    act(() => result.current.setShortcut("open", undefined));
    await waitFor(() => expect(lastPatch().shortcuts).toEqual({ help: null }));
    expect(resolveKeymap(result.current.shortcuts)).toMatchObject({ open: KEYMAP.open, help: null });
    expect(Object.keys(result.current.shortcuts)).toEqual(["help"]);
  });

  it("resets every shortcut at once", async () => {
    const result = await loaded({ shortcuts: { open: "Control+K", help: null } });
    act(() => result.current.resetShortcuts());
    await waitFor(() => expect(lastPatch().shortcuts).toEqual({}));
    expect(resolveKeymap(result.current.shortcuts)).toEqual(KEYMAP);
  });
});

describe("useSettings Convert on drop", () => {
  const routes = { csv: { to: "xlsx", updatedAt: 7, onDrop: true }, png: { to: "jpg", updatedAt: 8, onDrop: "yes" } };

  it("reads the switch of each remembered route and treats anything but true as off", async () => {
    const result = await loaded({ routes });
    expect(result.current.routes).toEqual({ csv: { to: "xlsx", updatedAt: 7, onDrop: true }, png: { to: "jpg", updatedAt: 8 } });
  });

  it("turns the switch on and off for a remembered route only, and saves it", async () => {
    const result = await loaded({ routes });
    act(() => result.current.setRouteOnDrop("png", true));
    act(() => result.current.setRouteOnDrop("tsv", true));
    await waitFor(() => expect(lastPatch().routes.png).toEqual({ to: "jpg", updatedAt: 8, onDrop: true }));
    expect(lastPatch().routes.tsv).toBeUndefined();
    act(() => result.current.setRouteOnDrop("csv", false));
    await waitFor(() => expect(lastPatch().routes.csv).toEqual({ to: "xlsx", updatedAt: 7 }));
  });

  it("keeps the switch when the same target is remembered again and drops it when the target changes", async () => {
    const result = await loaded({ routes });
    act(() => result.current.rememberRoute("csv", "xlsx"));
    expect(result.current.routes.csv).toMatchObject({ to: "xlsx", onDrop: true });
    act(() => result.current.rememberRoute("csv", "parquet"));
    expect(result.current.routes.csv.to).toBe("parquet");
    expect(result.current.routes.csv.onDrop).toBeUndefined();
  });

  it("forgets one route and leaves the others", async () => {
    const result = await loaded({ routes: { ...routes, csv: { to: "parquet", updatedAt: 7 } } });
    act(() => result.current.removeRoute("csv"));
    await waitFor(() => expect(Object.keys(lastPatch().routes)).toEqual(["png"]));
    expect(result.current.propose("csv", ["parquet", "xlsx"])).toBe("xlsx");
  });
});
