import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ getCurrentWindow: vi.fn() }));

vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: mocks.getCurrentWindow }));

import { useMaximized, useWindowTitle, withWindow } from "./useWindowState";

let resized: () => void;
const stop = vi.fn();
const appWindow = {
  isMaximized: vi.fn(),
  onResized: vi.fn(),
  setTitle: vi.fn(),
};

const settle = () => act(async () => {});

beforeEach(() => {
  mocks.getCurrentWindow.mockReset().mockReturnValue(appWindow);
  stop.mockReset();
  appWindow.isMaximized.mockReset().mockResolvedValue(false);
  appWindow.onResized.mockReset().mockImplementation((handler: () => void) => {
    resized = handler;
    return Promise.resolve(stop);
  });
  appWindow.setTitle.mockReset().mockResolvedValue(undefined);
});

afterEach(cleanup);

describe("withWindow", () => {
  it("swallows a missing window and a refused call", async () => {
    mocks.getCurrentWindow.mockImplementationOnce(() => {
      throw new Error("no webview");
    });
    const action = vi.fn();
    expect(() => withWindow(action)).not.toThrow();
    expect(action).not.toHaveBeenCalled();
    withWindow(() => Promise.reject(new Error("denied")));
    await settle();
  });
});

describe("useMaximized", () => {
  it("reads the window and follows each resize", async () => {
    appWindow.isMaximized.mockResolvedValue(true);
    const { result } = renderHook(() => useMaximized());
    expect(result.current).toBe(false);
    await settle();
    expect(result.current).toBe(true);
    appWindow.isMaximized.mockResolvedValue(false);
    await act(async () => resized());
    expect(result.current).toBe(false);
  });

  it("stops listening on unmount", async () => {
    const view = renderHook(() => useMaximized());
    await settle();
    expect(stop).not.toHaveBeenCalled();
    view.unmount();
    expect(stop).toHaveBeenCalledOnce();
  });

  it("stops a listener that arrives after unmount", async () => {
    let listening!: (value: () => void) => void;
    appWindow.onResized.mockReturnValue(new Promise((resolve) => (listening = resolve)));
    renderHook(() => useMaximized()).unmount();
    await act(async () => listening(stop));
    expect(stop).toHaveBeenCalledOnce();
  });

  it("stays unmaximized when the window refuses", async () => {
    appWindow.isMaximized.mockRejectedValue(new Error("denied"));
    appWindow.onResized.mockRejectedValue(new Error("denied"));
    const view = renderHook(() => useMaximized());
    await settle();
    expect(view.result.current).toBe(false);
    view.unmount();
  });

  it("stays unmaximized outside the app", () => {
    mocks.getCurrentWindow.mockImplementation(() => {
      throw new Error("no webview");
    });
    const view = renderHook(() => useMaximized());
    expect(view.result.current).toBe(false);
    view.unmount();
  });
});

describe("useWindowTitle", () => {
  it("sets the title only when it changes", () => {
    const view = renderHook((title: string) => useWindowTitle(title), { initialProps: "Iqleb" });
    view.rerender("Iqleb");
    view.rerender("");
    expect(appWindow.setTitle.mock.calls).toEqual([["Iqleb"], [""]]);
  });
});
