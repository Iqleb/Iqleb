import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { historyEntry } from "./testing/sessionFixtures";

const mocks = vi.hoisted(() => ({ settings: (_: unknown) => {}, unread: (_: unknown) => {}, history: [] as unknown[] }));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string) => {
    if (command === "load_history") return Promise.resolve(mocks.history);
    if (command !== "load_settings") return Promise.resolve(null);
    return new Promise((resolve, reject) => {
      mocks.settings = resolve;
      mocks.unread = reject;
    });
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

import App from "./App";

const list = () => screen.queryByRole("navigation", { name: "Conversions" });
const listWidth = () => document.querySelector<HTMLElement>(".frame__body")!.style.getPropertyValue("--list-w");

beforeEach(() => {
  window.localStorage.clear();
  mocks.history = [historyEntry({ id: "one", finishedAt: 2 }), historyEntry({ id: "two", finishedAt: 1 })];
});

afterEach(cleanup);

describe("the Conversions list waits for the settings", () => {
  it("is not drawn while the history is there and the settings are not, then opens at its stored width", async () => {
    render(<App />);
    await act(async () => {});
    expect(screen.getByRole("button", { name: "Conversions" }).getAttribute("aria-pressed")).toBe("false");
    expect(list()).toBeNull();
    await act(async () => mocks.settings({ listWidth: 300 }));
    expect(list()).toBeTruthy();
    expect(listWidth()).toBe("300px");
  });

  it("opens at the default width when the settings cannot be read", async () => {
    render(<App />);
    await act(async () => {});
    await act(async () => mocks.unread(new Error("unreadable")));
    expect(list()).toBeTruthy();
    expect(listWidth()).toBe("240px");
  });
});
