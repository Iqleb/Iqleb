import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_FINDER_MENU_STATUS, COMMAND_SET_FINDER_MENU, type FinderMenu } from "../ipc.generated";
import { platform, setPlatform } from "../platform";
import { deferred } from "../testing/deferred";
import { useFinderMenu } from "./useFinderMenu";

const on: FinderMenu = { enabled: true, state: "installed" };
const off: FinderMenu = { enabled: false, state: "absent" };
const started = platform();

beforeEach(() => {
  setPlatform("macos");
  mocks.invoke.mockReset();
  mocks.invoke.mockResolvedValue(on);
});

afterEach(() => {
  cleanup();
  setPlatform(started);
});

async function read() {
  const view = renderHook(() => useFinderMenu());
  await waitFor(() => expect(view.result.current.finderMenu).toEqual(on));
  return view.result;
}

describe("useFinderMenu", () => {
  it.each(["windows", "linux"] as const)("has no menu and asks nothing on %s", async (os) => {
    setPlatform(os);
    const { result } = renderHook(() => useFinderMenu());
    await act(async () => {});

    expect(result.current.finderMenu).toBeNull();
    expect(mocks.invoke).not.toHaveBeenCalled();
  });

  it("reads the menu once on a Mac", async () => {
    await read();

    expect(mocks.invoke.mock.calls).toEqual([[COMMAND_FINDER_MENU_STATUS]]);
  });

  it("has no menu to show for an app that cannot manage one, or when the question fails", async () => {
    for (const answer of [() => Promise.resolve({ enabled: true, state: "unavailable" }), () => Promise.reject("no host")]) {
      mocks.invoke.mockImplementation(answer);
      const { result, unmount } = renderHook(() => useFinderMenu());
      await act(async () => {});

      expect(result.current.finderMenu).toBeNull();
      unmount();
    }
  });

  it("shows the new choice at once and then what the host answers", async () => {
    const result = await read();
    const answer = deferred<FinderMenu>();
    mocks.invoke.mockReturnValue(answer.promise);
    let changed!: Promise<void>;

    act(() => void (changed = result.current.setFinderMenu(false)));

    expect(result.current.finderMenu).toEqual({ enabled: false, state: "installed", pending: true });
    expect(mocks.invoke).toHaveBeenLastCalledWith(COMMAND_SET_FINDER_MENU, { enabled: false });
    await act(async () => {
      answer.resolve(off);
      await changed;
    });
    expect(result.current.finderMenu).toEqual(off);
  });

  it("asks again after a refused change and hands the failure to the caller", async () => {
    const result = await read();
    const failure = { kind: "app-file-failed", message: "denied", fields: {} };
    mocks.invoke.mockImplementation((command: string) =>
      command === COMMAND_SET_FINDER_MENU ? Promise.reject(failure) : Promise.resolve({ enabled: false, state: "installed" }),
    );

    await act(async () => {
      await expect(result.current.setFinderMenu(false)).rejects.toBe(failure);
    });

    expect(result.current.finderMenu).toEqual({ enabled: false, state: "installed" });
    expect(mocks.invoke).toHaveBeenLastCalledWith(COMMAND_FINDER_MENU_STATUS);
  });
});
