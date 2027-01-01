import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_APP_INFO, COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { loadAppInfo } from "../platform";
import { useSettings } from "./useSettings";

const recorded = () =>
  mocks.invoke.mock.calls
    .filter(([command, args]) => command === COMMAND_SAVE_SETTINGS && "lastSeenVersion" in args.patch)
    .map(([, args]) => args.patch.lastSeenVersion);

async function loaded(settings: Record<string, unknown> | null) {
  mocks.invoke.mockImplementation((command: string) =>
    Promise.resolve(command === COMMAND_LOAD_SETTINGS ? settings : undefined),
  );
  const hook = renderHook(() => useSettings());
  await waitFor(() => expect(hook.result.current.loaded).toBe(true));
  return hook.result;
}

beforeAll(async () => {
  mocks.invoke.mockImplementation((command: string) =>
    Promise.resolve(command === COMMAND_APP_INFO ? { version: "0.1.0", platform: "linux" } : undefined),
  );
  await loadAppInfo();
});
beforeEach(() => mocks.invoke.mockReset());
afterEach(cleanup);

describe("useSettings what's new", () => {
  it("records a fresh install at once and shows nothing", async () => {
    const result = await loaded({});
    expect(result.current.whatsNewShown).toBe(false);
    expect(recorded()).toContain("0.1.0");
  });

  it("records an upgrade only once the banner is shown, and once", async () => {
    const result = await loaded({ lastSeenVersion: "0.0.9" });
    expect(result.current.whatsNewShown).toBe(true);
    expect(recorded()).toEqual([]);
    act(() => result.current.markWhatsNewShown());
    act(() => result.current.markWhatsNewShown());
    expect(recorded()).toEqual(["0.1.0"]);
    expect(result.current.whatsNewShown).toBe(true);
    act(() => result.current.dismissWhatsNew());
    expect(result.current.whatsNewShown).toBe(false);
  });

  it("shows nothing once the version has been seen", async () => {
    const result = await loaded({ lastSeenVersion: "0.1.0" });
    expect(result.current.whatsNewShown).toBe(false);
    expect(recorded()).toEqual([]);
  });

  it("records and shows nothing when the settings cannot be read", async () => {
    const result = await loaded(null);
    expect(result.current.whatsNewShown).toBe(false);
    expect(recorded()).toEqual([]);
  });
});
