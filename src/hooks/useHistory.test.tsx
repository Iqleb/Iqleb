import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listeners: new Map<string, () => void>(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (event: string, handler: () => void) => {
    mocks.listeners.set(event, handler);
    return Promise.resolve(() => {});
  },
}));

import { COMMAND_CLEAR_HISTORY, COMMAND_LOAD_HISTORY, COMMAND_REMOVE_HISTORY_ENTRIES, EVENT_HISTORY_CHANGED, type HistoryEntry } from "../ipc.generated";
import { deferred } from "../testing/deferred";
import { historyEntry } from "../testing/sessionFixtures";
import { useHistory } from "./useHistory";

let stored: HistoryEntry[] = [];
let removal: (ids: string[]) => Promise<boolean> = () => Promise.resolve(true);

beforeEach(() => {
  stored = ["c", "b", "a"].map((id) => historyEntry({ id }));
  removal = (ids) => {
    stored = stored.filter((entry) => !ids.includes(entry.id));
    return Promise.resolve(true);
  };
  mocks.listeners.clear();
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args?: { ids: string[] }) => {
    if (command === COMMAND_LOAD_HISTORY) return Promise.resolve(stored);
    if (command === COMMAND_REMOVE_HISTORY_ENTRIES) return removal(args!.ids);
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

const calls = (command: string) => mocks.invoke.mock.calls.filter(([name]) => name === command);
const ids = (result: { current: ReturnType<typeof useHistory> }) => result.current.entries.map((entry) => entry.id);

async function loaded() {
  const onError = vi.fn();
  const view = renderHook(() => useHistory(onError));
  await waitFor(() => expect(ids(view.result)).toEqual(["c", "b", "a"]));
  return { ...view, onError };
}

describe("useHistory load", () => {
  it("ignores an older overlapping load that finishes after a newer one", async () => {
    const first = deferred<HistoryEntry[]>();
    const second = deferred<HistoryEntry[]>();
    const queue = [first.promise, second.promise];
    mocks.invoke.mockImplementation((command: string) => {
      if (command === COMMAND_LOAD_HISTORY) return queue.shift()!;
      return Promise.resolve(null);
    });
    const onError = vi.fn();
    const { result } = renderHook(() => useHistory(onError));
    await waitFor(() => expect(mocks.listeners.has(EVENT_HISTORY_CHANGED)).toBe(true));

    await act(async () => mocks.listeners.get(EVENT_HISTORY_CHANGED)?.());
    await act(async () => second.resolve([historyEntry({ id: "newer" })]));
    expect(ids(result)).toEqual(["newer"]);
    expect(result.current.loaded).toBe(true);
    expect(result.current.loadFailed).toBe(false);

    await act(async () => first.resolve([historyEntry({ id: "stale" })]));
    expect(ids(result)).toEqual(["newer"]);
    expect(onError).not.toHaveBeenCalled();
  });

  it("ignores a stale rejection that settles after a newer load succeeded", async () => {
    const first = deferred<HistoryEntry[]>();
    const second = deferred<HistoryEntry[]>();
    const queue = [first.promise, second.promise];
    mocks.invoke.mockImplementation((command: string) => {
      if (command === COMMAND_LOAD_HISTORY) return queue.shift()!;
      return Promise.resolve(null);
    });
    const onError = vi.fn();
    const { result } = renderHook(() => useHistory(onError));
    await waitFor(() => expect(mocks.listeners.has(EVENT_HISTORY_CHANGED)).toBe(true));

    await act(async () => mocks.listeners.get(EVENT_HISTORY_CHANGED)?.());
    await act(async () => second.resolve([historyEntry({ id: "newer" })]));
    await act(async () => first.reject(new Error("stale failure")));

    expect(ids(result)).toEqual(["newer"]);
    expect(result.current.loadFailed).toBe(false);
    expect(onError).not.toHaveBeenCalled();
  });

  it("reports a load failure, marks loadFailed, preserves existing entries, and recovers on the next load", async () => {
    const failure = { kind: "app-file-failed", message: "corrupt", fields: { path: "/cfg/history.json", detail: "corrupt" } };
    const { result, onError } = await loaded();

    mocks.invoke.mockImplementation((command: string) =>
      command === COMMAND_LOAD_HISTORY ? Promise.reject(failure) : Promise.resolve(null),
    );
    await act(async () => mocks.listeners.get(EVENT_HISTORY_CHANGED)?.());

    expect(onError).toHaveBeenCalledExactlyOnceWith(failure);
    expect(result.current.loaded).toBe(true);
    expect(result.current.loadFailed).toBe(true);
    expect(ids(result)).toEqual(["c", "b", "a"]);

    const updated = [historyEntry({ id: "recovered" })];
    mocks.invoke.mockImplementation((command: string) =>
      command === COMMAND_LOAD_HISTORY ? Promise.resolve(updated) : Promise.resolve(null),
    );
    await act(async () => mocks.listeners.get(EVENT_HISTORY_CHANGED)?.());

    expect(result.current.loadFailed).toBe(false);
    expect(ids(result)).toEqual(["recovered"]);
  });
});

describe("useHistory remove", () => {
  it("asks the app to remove exactly the given ids and drops their rows at once", async () => {
    const { result } = await loaded();

    act(() => result.current.remove(["c", "a"]));
    expect(ids(result)).toEqual(["b"]);

    await waitFor(() => expect(calls(COMMAND_REMOVE_HISTORY_ENTRIES)).toHaveLength(1));
    expect(calls(COMMAND_REMOVE_HISTORY_ENTRIES)).toEqual([[COMMAND_REMOVE_HISTORY_ENTRIES, { ids: ["c", "a"] }]]);
    await act(async () => mocks.listeners.get(EVENT_HISTORY_CHANGED)?.());
    expect(ids(result)).toEqual(["b"]);
  });

  it("shows the rows again when the file belongs to a newer version and nothing was removed", async () => {
    removal = () => Promise.resolve(false);
    const { result, onError } = await loaded();

    act(() => result.current.remove(["c"]));
    expect(ids(result)).toEqual(["b", "a"]);

    await waitFor(() => expect(ids(result)).toEqual(["c", "b", "a"]));
    expect(onError).not.toHaveBeenCalled();
  });

  it("shows the rows again and reports the failure when the removal is refused", async () => {
    const refusal = { kind: "internal", message: "disk", fields: {} };
    removal = () => Promise.reject(refusal);
    const { result, onError } = await loaded();

    act(() => result.current.remove(["c"]));

    await waitFor(() => expect(onError).toHaveBeenCalledWith(refusal));
    await waitFor(() => expect(ids(result)).toEqual(["c", "b", "a"]));
  });
});

describe("useHistory clear", () => {
  it.each([true, false])("answers what the host answered: %s", async (answer) => {
    const { result, onError } = await loaded();
    mocks.invoke.mockImplementation((command: string) => Promise.resolve(command === COMMAND_CLEAR_HISTORY ? answer : stored));

    expect(await result.current.clear()).toBe(answer);
    expect(onError).not.toHaveBeenCalled();
  });

  it("answers null and reports the failure when the host refuses", async () => {
    const refusal = { kind: "internal", message: "disk", fields: {} };
    const { result, onError } = await loaded();
    mocks.invoke.mockImplementation(() => Promise.reject(refusal));

    expect(await result.current.clear()).toBeNull();
    expect(onError).toHaveBeenCalledExactlyOnceWith(refusal);
  });
});
