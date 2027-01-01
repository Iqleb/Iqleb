import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ refusal: null as unknown, held: null as Promise<void> | null, stored: {} as Record<string, unknown> }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: async (command: string, args?: { patch: Record<string, unknown> }) => {
    if (command === "load_settings") return {};
    if (command !== "save_settings") return null;
    const { refusal, held } = mocks;
    await held;
    if (refusal) throw refusal;
    Object.assign(mocks.stored, args!.patch);
    return null;
  },
}));

import { useSettings } from "./useSettings";

const LOCKED = { kind: "app-file-locked", message: "busy", fields: { file: "settings.json" } };

afterEach(() => {
  cleanup();
  Object.assign(mocks, { refusal: null, held: null, stored: {} });
});

async function loaded() {
  const { result } = renderHook(() => useSettings());
  await waitFor(() => expect(result.current.loaded).toBe(true));
  await act(async () => {});
  return result;
}

describe("a refused save", () => {
  it.each([
    ["a setting", (settings: ReturnType<typeof useSettings>) => settings.setCodec("zstd")],
    ["the first light", (settings: ReturnType<typeof useSettings>) => settings.markFirstLightSeen()],
    ["the terminal", (settings: ReturnType<typeof useSettings>) => settings.setTerminalOpen(true)],
    ["a width", (settings: ReturnType<typeof useSettings>) => settings.setIslandWidth("list", 300, true)],
  ])("of %s is kept until it is dismissed", async (_, change) => {
    const result = await loaded();
    expect(result.current.saveFailed).toBeNull();
    mocks.refusal = LOCKED;
    await act(async () => change(result.current));
    expect(result.current.saveFailed).toEqual(LOCKED);
    act(() => result.current.dismissSaveFailed());
    expect(result.current.saveFailed).toBeNull();
  });

  it("goes along with the next save of something else, and only then the notice goes", async () => {
    const result = await loaded();
    mocks.refusal = LOCKED;
    await act(async () => result.current.setCodec("zstd"));
    expect(mocks.stored.codec).not.toBe("zstd");
    await act(async () => result.current.setIslandWidth("list", 300, true));
    expect(result.current.saveFailed).toEqual(LOCKED);
    mocks.refusal = null;
    await act(async () => result.current.setTerminalOpen(true));
    expect(mocks.stored).toMatchObject({ codec: "zstd", listWidth: 300, terminalOpen: true });
    expect(result.current.saveFailed).toBeNull();
  });

  it("is not reported once a later save has stored it", async () => {
    const result = await loaded();
    let answer = () => {};
    mocks.held = new Promise((resolve) => (answer = resolve));
    mocks.refusal = LOCKED;
    await act(async () => result.current.setCodec("zstd"));
    Object.assign(mocks, { held: null, refusal: null });
    await act(async () => result.current.setTerminalOpen(true));
    expect(mocks.stored).toMatchObject({ codec: "zstd", terminalOpen: true });
    await act(async () => answer());
    expect(result.current.saveFailed).toBeNull();
  });
});
