import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_ICON_FITS, type IconFit } from "../ipc.generated";
import { useIconFits } from "./useIconFits";
import { deferred } from "../testing/deferred";

const fit = (width: number): IconFit => ({ width, height: width, ico: true, icns: false });

const render = (paths: string[]) => renderHook((props: string[]) => useIconFits(props), { initialProps: paths });

afterEach(() => {
  cleanup();
  mocks.invoke.mockReset();
});

describe("useIconFits", () => {
  it.each([[[]], [["/d/table.csv", "/d/unknown.zzz"]]])("asks nothing about %j", (paths) => {
    expect(render(paths).result.current.size).toBe(0);
    expect(mocks.invoke).not.toHaveBeenCalled();
  });

  it("asks only about pictures and maps each to its fit", async () => {
    mocks.invoke.mockResolvedValue([fit(64), null]);
    const { result } = render(["/d/a.png", "/d/table.csv", "/d/b.png"]);
    await waitFor(() => expect(result.current.size).toBe(2));
    expect([...result.current]).toEqual([
      ["/d/a.png", fit(64)],
      ["/d/b.png", null],
    ]);
    expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith(COMMAND_ICON_FITS, { paths: ["/d/a.png", "/d/b.png"] });
  });

  it("asks once for equal paths in a new array", () => {
    mocks.invoke.mockReturnValue(new Promise(() => {}));
    const view = render(["/d/a.png"]);
    view.rerender(["/d/a.png"]);
    expect(mocks.invoke).toHaveBeenCalledOnce();
  });

  it("ignores an answer for paths that were replaced", async () => {
    const first = deferred();
    const second = deferred();
    mocks.invoke.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    const view = render(["/d/a.png"]);
    view.rerender(["/d/b.png"]);
    await act(async () => second.resolve([fit(32)]));
    await act(async () => first.resolve([fit(64)]));
    expect([...view.result.current]).toEqual([["/d/b.png", fit(32)]]);
  });

  it("empties when the pictures go away", async () => {
    mocks.invoke.mockResolvedValue([fit(64)]);
    const view = render(["/d/a.png"]);
    await waitFor(() => expect(view.result.current.size).toBe(1));
    view.rerender([]);
    expect(view.result.current.size).toBe(0);
  });

  it.each([
    ["a refusal", () => Promise.reject(new Error("no"))],
    ["an answer that is not a list", () => Promise.resolve(null)],
  ])("stays empty after %s", async (_, answer) => {
    mocks.invoke.mockImplementation(answer);
    const { result } = render(["/d/a.png"]);
    await act(async () => {});
    expect(result.current.size).toBe(0);
  });
});
