import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  settings: {} as Record<string, unknown>,
  saved: [] as { language: string }[],
  loads: new Map<string, { finish: () => void; fail: () => void }>(),
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string, args?: { patch: { language: string } }) => {
    if (command === "save_settings") mocks.saved.push(args!.patch);
    return Promise.resolve(command === "load_settings" ? mocks.settings : null);
  },
}));
vi.mock("../i18n", async (original) => {
  const actual = await original<typeof import("../i18n")>();
  const MESSAGES: typeof actual.MESSAGES = { en: actual.MESSAGES.en };
  const loadMessages = (lang: string) =>
    new Promise<void>((resolve, reject) =>
      mocks.loads.set(lang, {
        finish: () => {
          MESSAGES[lang] = actual.MESSAGES[lang];
          resolve();
        },
        fail: () => reject(new Error("no file")),
      }),
    );
  return { ...actual, MESSAGES, loadMessages };
});

import { MESSAGES } from "../i18n";
import { useSettings } from "./useSettings";

beforeEach(() => {
  for (const lang of Object.keys(MESSAGES)) if (lang !== "en") delete MESSAGES[lang];
  mocks.settings = {};
  mocks.loads.clear();
  mocks.saved = [];
  window.localStorage.clear();
});
afterEach(cleanup);

async function start() {
  const { result } = renderHook(() => useSettings());
  await waitFor(() => expect(result.current.loaded).toBe(true));
  return result;
}

it("keeps the old language until the messages of the new one are loaded", async () => {
  const result = await start();
  act(() => result.current.setLang("ar"));
  expect(result.current.lang).toBe("en");
  await act(async () => mocks.loads.get("ar")!.fail());
  expect(result.current.lang).toBe("en");
  act(() => result.current.setLang("ar"));
  await act(async () => mocks.loads.get("ar")!.finish());
  expect(result.current.lang).toBe("ar");
});

it("shows the language chosen last when an earlier one finishes loading later", async () => {
  const result = await start();
  act(() => result.current.setLang("es"));
  act(() => result.current.setLang("fr"));
  await act(async () => mocks.loads.get("fr")!.finish());
  await act(async () => mocks.loads.get("es")!.finish());
  expect(result.current.lang).toBe("fr");
});

it("shows the language of the settings file once it is loaded", async () => {
  mocks.settings = { language: "ar", target: "csv" };
  const { result } = renderHook(() => useSettings());
  await waitFor(() => expect(mocks.loads.has("ar")).toBe(true));
  expect(result.current.loaded).toBe(false);
  await act(async () => mocks.loads.get("ar")!.finish());
  expect(result.current.lang).toBe("ar");
  expect(result.current.target).toBe("csv");
});

it("keeps the saved language and the other settings when that language does not load", async () => {
  mocks.settings = { language: "ar", target: "csv" };
  const { result } = renderHook(() => useSettings());
  await waitFor(() => expect(mocks.loads.has("ar")).toBe(true));
  await act(async () => mocks.loads.get("ar")!.fail());
  expect(result.current.lang).toBe("en");
  expect(result.current.target).toBe("csv");
  expect(mocks.saved.at(-1)!.language).toBe("ar");
  act(() => result.current.setLang("fr"));
  await act(async () => mocks.loads.get("fr")!.finish());
  expect(mocks.saved.at(-1)!.language).toBe("fr");
});

it("shows English left to right, and keeps the choice, when the remembered language did not load", async () => {
  window.localStorage.setItem("iqleb.language", "ar");
  document.documentElement.setAttribute("dir", "rtl");
  const result = await start();
  expect(result.current.lang).toBe("en");
  expect(document.documentElement.dir).toBe("ltr");
  expect(mocks.saved.at(-1)!.language).toBe("ar");
});

it("shows the stored language when one chosen before the settings arrive could not be loaded", async () => {
  mocks.settings = { language: "ar" };
  const { result } = renderHook(() => useSettings());
  await waitFor(() => expect(mocks.loads.has("ar")).toBe(true));
  act(() => result.current.setLang("fr"));
  await act(async () => mocks.loads.get("fr")!.fail());
  await act(async () => mocks.loads.get("ar")!.finish());
  expect(result.current.lang).toBe("ar");
  expect(mocks.saved.at(-1)!.language).toBe("ar");
});

it("saves the stored language, not the shown one, while a chosen language loads and after its texts could not be loaded", async () => {
  mocks.settings = { language: "ar" };
  const { result } = renderHook(() => useSettings());
  await waitFor(() => expect(mocks.loads.has("ar")).toBe(true));
  await act(async () => mocks.loads.get("ar")!.fail());
  act(() => result.current.setLang("fr"));
  act(() => result.current.setTarget("csv"));
  await waitFor(() => expect(mocks.saved.at(-1)).toMatchObject({ target: "csv", language: "ar" }));
  await act(async () => mocks.loads.get("fr")!.fail());
  act(() => result.current.setTarget("orc"));
  await waitFor(() => expect(mocks.saved.at(-1)).toMatchObject({ target: "orc", language: "ar" }));
  expect(result.current.lang).toBe("en");
});
