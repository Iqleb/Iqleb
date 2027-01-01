import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useNarrow } from "./useNarrow";

function media(matches: boolean) {
  const listeners = new Set<() => void>();
  const query = {
    matches,
    addEventListener: (_: string, listener: () => void) => listeners.add(listener),
    removeEventListener: (_: string, listener: () => void) => listeners.delete(listener),
  };
  const matchMedia = vi.fn(() => query);
  vi.stubGlobal("matchMedia", matchMedia);
  const set = (next: boolean) => {
    query.matches = next;
    listeners.forEach((listener) => listener());
  };
  return { listeners, matchMedia, set };
}

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("useNarrow", () => {
  it.each([true, false])("starts from the query's answer %s", (matches) => {
    const { matchMedia } = media(matches);
    expect(renderHook(() => useNarrow()).result.current).toBe(matches);
    expect(matchMedia).toHaveBeenCalledWith("(max-width: 560px)");
  });

  it("follows the window as it narrows and widens", () => {
    const { set } = media(false);
    const { result } = renderHook(() => useNarrow());
    act(() => set(true));
    expect(result.current).toBe(true);
    act(() => set(false));
    expect(result.current).toBe(false);
  });

  it("keeps one listener across renders and drops it on unmount", () => {
    const { listeners } = media(false);
    const view = renderHook(() => useNarrow());
    view.rerender();
    expect(listeners.size).toBe(1);
    view.unmount();
    expect(listeners.size).toBe(0);
  });

  it("is wide where the webview has no media queries", () => {
    vi.stubGlobal("matchMedia", undefined);
    expect(renderHook(() => useNarrow()).result.current).toBe(false);
  });
});
