import { act, cleanup, render, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ settings: undefined as undefined | ((value: unknown) => void), saved: [] as unknown[] }));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string, args?: { patch?: unknown }) => {
    if (command === "load_settings") return new Promise((resolve) => (mocks.settings = resolve));
    if (command === "save_settings") mocks.saved.push(args?.patch);
    return Promise.resolve(null);
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

import App from "../App";
import { storedLang } from "../language";

function firstCommit(remembered?: string) {
  if (remembered !== undefined) window.localStorage.setItem("iqleb.language", remembered);
  const { container } = render(<App />);
  const root = document.documentElement;
  return { lang: root.lang, dir: root.dir, text: container.textContent ?? "" };
}

beforeEach(() => {
  mocks.settings = undefined;
  mocks.saved = [];
  window.localStorage.clear();
  document.documentElement.setAttribute("lang", "en");
  document.documentElement.setAttribute("dir", "ltr");
});

afterEach(cleanup);

describe("the first commit follows the remembered language", () => {
  it("is Arabic and right-to-left for a remembered ar", () => {
    const first = firstCommit("ar");
    expect(first.lang).toBe("ar");
    expect(first.dir).toBe("rtl");
    expect(first.text).not.toContain("Search files");
  });

  it.each([[undefined], ["xx"], ["ar-SA"], ["AR"], ["null"], ["1"], [""]])(
    "is English and left-to-right for %j",
    (remembered) => {
      const first = firstCommit(remembered);
      expect(first.lang).toBe("en");
      expect(first.dir).toBe("ltr");
      expect(first.text).toContain("Search files, formats and commands");
    },
  );

  it("stays English when storage throws", () => {
    const get = vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    const first = firstCommit();
    get.mockRestore();
    expect(first.lang).toBe("en");
    expect(storedLang()).toBe("en");
  });
});

describe("a first start on an Arabic computer", () => {
  beforeEach(() => vi.spyOn(window.navigator, "language", "get").mockReturnValue("ar-SY"));
  afterEach(() => vi.restoreAllMocks());

  it("is Arabic and right-to-left in the first commit, and saves that language", async () => {
    const first = firstCommit();
    expect([first.lang, first.dir]).toEqual(["ar", "rtl"]);
    await act(async () => mocks.settings?.({}));
    await waitFor(() => expect(mocks.saved).toContainEqual(expect.objectContaining({ language: "ar" })));
  });

  it("gives way to the language in the settings file", async () => {
    firstCommit();
    await act(async () => mocks.settings?.({ language: "en" }));
    await waitFor(() => expect(document.documentElement.lang).toBe("en"));
  });
});

describe("the settings file stays the source of truth", () => {
  it("overwrites the mirror and the document when it names another language", async () => {
    firstCommit("ar");
    await act(async () => mocks.settings?.({ language: "fr" }));
    await waitFor(() => expect(document.documentElement.lang).toBe("fr"));
    expect(document.documentElement.dir).toBe("ltr");
    expect(window.localStorage.getItem("iqleb.language")).toBe("fr");
  });

  it("keeps the remembered language when the file names none or garbage", async () => {
    firstCommit("es");
    await act(async () => mocks.settings?.({ language: "klingon" }));
    await waitFor(() => expect(mocks.saved.length).toBeGreaterThan(0));
    expect(document.documentElement.lang).toBe("es");
    expect(window.localStorage.getItem("iqleb.language")).toBe("es");
  });

  it("mirrors a language chosen after the load", async () => {
    firstCommit();
    await act(async () => mocks.settings?.({ language: "en" }));
    await waitFor(() => expect(mocks.saved.length).toBeGreaterThan(0));
    expect(window.localStorage.getItem("iqleb.language")).toBe("en");
  });
});
