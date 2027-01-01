import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { DEFAULT_SAVING, withFolder } from "../saving";
import { useSettings } from "./useSettings";

const FOLDER = "C:\\Users\\dana\\out";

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

describe("useSettings saving defaults", () => {
  it("loads a settings file written before saving could be chosen", async () => {
    const result = await loaded({ target: "json", codec: "zstd" });
    expect(result.current.saving).toEqual(DEFAULT_SAVING);
    expect(result.current.codec).toBe("zstd");
    await waitFor(() => expect(lastPatch()).toMatchObject({ saveTo: null, ifExists: "number", recentFolders: [] }));
  });

  it("loads the stored folder, rule and recent folders", async () => {
    const result = await loaded({ saveTo: FOLDER, ifExists: "replace", recentFolders: [FOLDER, "D:\\out"] });
    expect(result.current.saving).toEqual({ saveTo: FOLDER, ifExists: "replace", recentFolders: [FOLDER, "D:\\out"] });
  });

  it("saves a chosen folder and survives a restart", async () => {
    const result = await loaded({});
    act(() => result.current.setSaving(withFolder({ ...DEFAULT_SAVING, ifExists: "replace" }, FOLDER)));
    await waitFor(() => expect(lastPatch()).toMatchObject({ saveTo: FOLDER, ifExists: "replace", recentFolders: [FOLDER] }));
    const saved = lastPatch();
    cleanup();
    const again = await loaded(saved);
    expect(again.current.saving).toEqual({ saveTo: FOLDER, ifExists: "replace", recentFolders: [FOLDER] });
  });
});
