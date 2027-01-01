import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { errorBody, makeTranslator, type Lang } from "../../i18n";
import type { AppError } from "../../ipc.generated";

const mocks = vi.hoisted(() => ({ refusal: null as unknown, saves: 0 }));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string) => {
    if (command === "load_settings") return Promise.resolve({ firstLightSeen: true, language: window.localStorage.getItem("iqleb.language") });
    if (command !== "save_settings") return Promise.resolve(null);
    mocks.saves += 1;
    return mocks.refusal ? Promise.reject(mocks.refusal) : Promise.resolve(null);
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: () => Promise.resolve(null) }));

import App from "../../App";

const FAILED: AppError = {
  kind: "app-file-failed",
  message: "Access is denied. (os error 5)",
  fields: { path: "C:\\Users\\u\\AppData\\Roaming\\iqleb\\settings.json", detail: "Access is denied. (os error 5)", detailTag: "foreign" },
};
const LOCKED: AppError = { kind: "app-file-locked", message: "busy", fields: { file: "settings.json" } };

const status = () => document.querySelector("footer.status")!;
const said = () => status().querySelector("p");
const toggleTerminal = () => fireEvent.click(status().querySelector(".status__toggle")!);

async function started(lang: Lang = "en") {
  window.localStorage.setItem("iqleb.language", lang);
  render(<App />);
  await waitFor(() => expect(mocks.saves).toBeGreaterThan(0));
  await act(async () => {});
  return makeTranslator(lang);
}

beforeEach(() => {
  mocks.refusal = null;
  mocks.saves = 0;
  window.localStorage.clear();
});

afterEach(cleanup);

describe("settings that could not be saved", () => {
  it.each([
    ["en", FAILED],
    ["en", LOCKED],
    ["ar", FAILED],
    ["es", FAILED],
    ["fr", LOCKED],
  ] as const)("are named once as an alert in the status line, with the reason and the next step (%s)", async (lang, refusal) => {
    mocks.refusal = refusal;
    const t = await started(lang);
    expect(screen.getAllByRole("alert")).toEqual([said()]);
    expect(said()!.textContent).toBe(`${t("warningPrefix")} ${t("settingsNotSaved")} ${errorBody(t, refusal)}`);
  });

  it("say nothing while every save works", async () => {
    await started();
    toggleTerminal();
    await act(async () => {});
    expect(said()).toBeNull();
  });

  it("are no longer named once a later save works", async () => {
    mocks.refusal = FAILED;
    await started();
    expect(said()).not.toBeNull();
    mocks.refusal = null;
    toggleTerminal();
    await waitFor(() => expect(said()).toBeNull());
  });

  it("go away on Dismiss, which keeps the focus in the status line, and come back with the next failure", async () => {
    mocks.refusal = FAILED;
    await started();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(said()).toBeNull();
    expect(document.activeElement).toBe(status().querySelector(".status__toggle"));
    toggleTerminal();
    await waitFor(() => expect(said()?.textContent).toContain("Access is denied."));
  });
});
