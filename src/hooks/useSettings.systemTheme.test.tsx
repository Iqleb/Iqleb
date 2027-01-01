import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  setTheme: vi.fn(() => Promise.resolve()),
  setBackgroundColor: vi.fn((_color: number[]) => Promise.resolve()),
  theme: vi.fn(() => Promise.resolve("dark")),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ setTheme: mocks.setTheme, setBackgroundColor: mocks.setBackgroundColor, theme: mocks.theme }),
}));

import { COMMAND_LOAD_SETTINGS } from "../ipc.generated";
import { detectPlatform, setPlatform } from "../platform";
import tokens from "../styles/tokens.css?raw";
import type { Theme } from "../theme";
import { useSettings } from "./useSettings";

const DARK_QUERY = "(prefers-color-scheme: dark)";
const system = { dark: false, listeners: new Set<() => void>() };

const frame = (block: string) => /--v8-frame: (#[0-9A-F]{6});/.exec(block)![1];
const light = frame(/:root \{([^}]*)\}/.exec(tokens)![1]);
const chosenDark = /\[data-theme="dark"\] \{([^}]*)\}/.exec(tokens)!;
const systemDark = /@media \(prefers-color-scheme: dark\) \{\s*([^{]+?) \{([^}]*)\}/.exec(tokens)!;

function paintedFrame() {
  const root = document.documentElement;
  if (window.matchMedia(DARK_QUERY).matches && root.matches(systemDark[1])) return frame(systemDark[2]);
  return root.matches('[data-theme="dark"]') ? frame(chosenDark[1]) : light;
}

async function choose(theme: Theme) {
  mocks.invoke.mockImplementation((command: string) => Promise.resolve(command === COMMAND_LOAD_SETTINGS ? { theme } : undefined));
  const view = renderHook(() => useSettings());
  await act(async () => {});
  expect(view.result.current.theme).toBe(theme);
  return view;
}

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.setTheme.mockClear();
  mocks.setBackgroundColor.mockClear();
  window.localStorage.clear();
  document.documentElement.removeAttribute("data-theme");
  system.dark = false;
  system.listeners.clear();
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: query === DARK_QUERY && system.dark,
    addEventListener: (_type: string, listener: () => void) => query === DARK_QUERY && system.listeners.add(listener),
    removeEventListener: (_type: string, listener: () => void) => system.listeners.delete(listener),
  }));
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  setPlatform(detectPlatform(navigator.userAgent));
});

describe("the system changes between light and dark while the app is open", () => {
  it("reads the three paints from the token file", () => {
    expect(light).toBe("#E8E8E8");
    expect(frame(chosenDark[1])).toBe("#151515");
    expect(frame(systemDark[2])).toBe("#151515");
    expect(systemDark[1]).toBe(':root:not([data-theme="light"])');
  });

  it("repaints with Match system chosen, with no attribute and no restart", async () => {
    await choose("system");
    expect(document.documentElement.hasAttribute("data-theme")).toBe(false);
    expect(paintedFrame()).toBe(light);
    system.dark = true;
    expect(document.documentElement.hasAttribute("data-theme")).toBe(false);
    expect(paintedFrame()).toBe("#151515");
    system.dark = false;
    expect(paintedFrame()).toBe(light);
    expect(mocks.setTheme).not.toHaveBeenCalled();
  });

  it("changes nothing while Light is chosen", async () => {
    await choose("light");
    system.dark = true;
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");
    expect(paintedFrame()).toBe(light);
    expect(mocks.setTheme).toHaveBeenLastCalledWith("light");
  });

  it("changes nothing while Dark is chosen", async () => {
    system.dark = true;
    await choose("dark");
    system.dark = false;
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
    expect(paintedFrame()).toBe("#151515");
    expect(mocks.setTheme).toHaveBeenLastCalledWith("dark");
  });

  it("follows the system again once Match system replaces Dark", async () => {
    setPlatform("windows");
    const { result } = await choose("dark");
    await act(async () => result.current.setTheme("system"));
    expect(paintedFrame()).toBe(light);
    system.dark = true;
    expect(paintedFrame()).toBe("#151515");
    expect(mocks.setTheme.mock.calls).toEqual([["dark"], [null]]);
  });

  it("then gives the window the system's theme on Linux, where no theme means light", async () => {
    setPlatform("linux");
    const { result } = await choose("light");
    await act(async () => result.current.setTheme("system"));
    expect(mocks.setTheme.mock.calls).toEqual([["light"], [null], ["dark"]]);
  });

  it("paints the window behind the page in the colour of the page on Linux, at the start and after every change", async () => {
    setPlatform("linux");
    const rules = document.head.appendChild(document.createElement("style"));
    const page = (color: string) => (rules.textContent = `body { background-color: ${color} } [data-theme="dark"] body { background-color: rgb(1, 1, 1) }`);
    page("rgb(232, 232, 232)");
    const { result, unmount } = await choose("system");
    page("rgb(21, 21, 21)");
    system.listeners.forEach((changed) => changed());
    await act(async () => result.current.setTheme("dark"));
    await act(async () => result.current.setTheme("light"));
    expect(mocks.setBackgroundColor.mock.calls).toEqual([[[232, 232, 232]], [[21, 21, 21]], [[1, 1, 1]], [[21, 21, 21]]]);
    expect(system.listeners.size).toBe(1);
    rules.remove();
    unmount();
    expect(system.listeners.size).toBe(0);
  });

  it("leaves that colour to the host elsewhere, which hears of every change there", async () => {
    setPlatform("windows");
    await choose("dark");
    expect(mocks.setBackgroundColor).not.toHaveBeenCalled();
    expect(system.listeners.size).toBe(0);
  });

  it("does not let a late answer about the desktop undo a theme chosen after it", async () => {
    setPlatform("linux");
    const { result } = await choose("dark");
    let answer = (_theme: string) => {};
    mocks.theme.mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)));
    await act(async () => result.current.setTheme("system"));
    await act(async () => result.current.setTheme("light"));
    await act(async () => answer("dark"));
    expect(mocks.setTheme.mock.calls).toEqual([["dark"], [null], ["light"]]);
  });
});
