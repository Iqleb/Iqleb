import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS } from "../ipc.generated";
import { useSettings } from "./useSettings";

beforeEach(() => {
  mocks.invoke.mockReset();
  window.localStorage.clear();
});

afterEach(cleanup);

it("keeps a language chosen during the load over the settings file and the mirror", async () => {
  let resolve!: (value: Record<string, unknown>) => void;
  const load = new Promise<Record<string, unknown>>((res) => (resolve = res));
  mocks.invoke.mockImplementation((command: string) =>
    command === COMMAND_LOAD_SETTINGS ? load : Promise.resolve(undefined),
  );
  window.localStorage.setItem("iqleb.language", "ar");
  const { result } = renderHook(() => useSettings());
  act(() => result.current.setLang("es"));
  expect(result.current.lang).toBe("es");
  await act(async () => {
    resolve({ language: "fr" });
    await load;
  });
  expect(result.current.lang).toBe("es");
  expect(window.localStorage.getItem("iqleb.language")).toBe("es");
  expect(document.documentElement.lang).toBe("es");
});
