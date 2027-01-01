import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { useSettings } from "./useSettings";

const OFFERED = ["parquet", "xlsx", "json"];

async function start(stored: Record<string, unknown>) {
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string) =>
    Promise.resolve(command === COMMAND_LOAD_SETTINGS ? stored : undefined),
  );
  const { result, unmount } = renderHook(() => useSettings());
  await waitFor(() => expect(result.current.loaded).toBe(true));
  return { result, unmount };
}

const savedSoFar = () =>
  mocks.invoke.mock.calls
    .filter(([command]) => command === COMMAND_SAVE_SETTINGS)
    .reduce<Record<string, unknown>>((file, [, args]) => ({ ...file, ...args.patch }), {});

beforeEach(() => window.localStorage.clear());
afterEach(cleanup);

describe("useSettings stored target", () => {
  it("proposes the usual target on the second start when nothing was converted", async () => {
    const first = await start({});
    await waitFor(() => expect(savedSoFar()).toHaveProperty("routes"));
    const file = savedSoFar();
    first.unmount();

    const second = await start(file);

    expect(second.result.current.propose("csv", OFFERED)).toBe("xlsx");
  });

  it("leaves the target of a file with remembered routes to the routes", async () => {
    const { result } = await start({ target: "json", routes: {} });

    expect(result.current.propose("csv", OFFERED)).toBe("xlsx");
  });

  it("keeps the single target of a settings file written before routes were remembered", async () => {
    const { result } = await start({ target: "json" });

    expect(result.current.propose("csv", OFFERED)).toBe("json");
  });
});
