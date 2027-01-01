import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { useSettings } from "./useSettings";

function load(settings: Record<string, unknown>) {
  mocks.invoke.mockImplementation((command: string) =>
    command === COMMAND_LOAD_SETTINGS ? Promise.resolve(settings) : Promise.resolve(undefined),
  );
}

const lastPatch = () =>
  mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_SAVE_SETTINGS).at(-1)?.[1].patch;

async function loaded(settings: Record<string, unknown>) {
  load(settings);
  const hook = renderHook(() => useSettings());
  await waitFor(() => expect(hook.result.current.loaded).toBe(true));
  return hook.result;
}

const csv = ["parquet", "xlsx", "json"];

beforeEach(() => mocks.invoke.mockReset());
afterEach(cleanup);

describe("useSettings remembered routes", () => {
  it("loads a settings file written before routes existed and keeps proposing its one target", async () => {
    const result = await loaded({ target: "json", codec: "zstd" });
    expect(result.current.routes).toEqual({});
    expect(result.current.rememberTargets).toBe(true);
    expect(result.current.codec).toBe("zstd");
    expect(result.current.propose("csv", csv)).toBe("json");
    expect(result.current.propose("png", ["jpg", "webp"])).toBe("jpg");
  });

  it("keeps proposing the old single target after a restart in which nothing was converted", async () => {
    await loaded({ target: "json" });
    await waitFor(() => expect(lastPatch()).toMatchObject({ target: "json", routes: {} }));
    const saved = lastPatch();
    cleanup();
    const result = await loaded(saved);
    expect(result.current.propose("csv", csv)).toBe("json");
  });

  it("proposes the usual counterpart when nothing is stored", async () => {
    const result = await loaded({});
    expect(result.current.propose("csv", csv)).toBe("xlsx");
  });

  it("proposes the route stored for the format over the old single target", async () => {
    const result = await loaded({ target: "json", routes: { csv: { to: "parquet", updatedAt: 7 }, bad: { to: 1 } } });
    expect(result.current.routes).toEqual({ csv: { to: "parquet", updatedAt: 7 } });
    expect(result.current.propose("csv", csv)).toBe("parquet");
    expect(result.current.propose("tsv", csv)).toBe("xlsx");
  });

  it("remembers a converted route for its format and saves it", async () => {
    const result = await loaded({});
    act(() => result.current.rememberRoute("csv", "parquet"));
    expect(result.current.propose("csv", csv)).toBe("parquet");
    await waitFor(() => expect(lastPatch().routes.csv).toMatchObject({ to: "parquet" }));
    expect(lastPatch().routes.csv.updatedAt).toBeTypeOf("number");
    expect(lastPatch().rememberTargets).toBe(true);
  });

  it("neither proposes nor records routes while remembering is off, and keeps the stored ones", async () => {
    const result = await loaded({ target: "json", rememberTargets: false, routes: { csv: { to: "parquet", updatedAt: 7 } } });
    expect(result.current.rememberTargets).toBe(false);
    expect(result.current.routes).toEqual({});
    expect(result.current.propose("csv", csv)).toBe("xlsx");
    act(() => result.current.rememberRoute("csv", "json"));
    act(() => result.current.setRememberTargets(true));
    expect(result.current.propose("csv", csv)).toBe("parquet");
    await waitFor(() => expect(lastPatch()).toMatchObject({ rememberTargets: true, routes: { csv: { to: "parquet", updatedAt: 7 } } }));
  });

  it("does not propose the old single target while remembering is off", async () => {
    const result = await loaded({ target: "json", rememberTargets: false });
    expect(result.current.propose("csv", csv)).toBe("xlsx");
  });
});
