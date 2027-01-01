import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { historyEntry } from "./testing/sessionFixtures";

type Answer = { resolve: (value: unknown) => void; reject: (error: unknown) => void };
const mocks = vi.hoisted(() => ({ answers: {} as Record<string, Answer> }));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string) =>
    command === "load_history" || command === "load_settings"
      ? new Promise((resolve, reject) => {
          mocks.answers[command] = { resolve, reject };
        })
      : Promise.resolve(null),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

import App from "./App";

const stored = [historyEntry({ id: "one", finishedAt: 2 }), historyEntry({ id: "two", finishedAt: 1 })];
const start = () => document.querySelector('[data-focus="start"]');
const light = () => document.querySelector(".light");
const recent = () => screen.queryByRole("heading", { name: "Recent" });
const list = () => screen.queryByRole("navigation", { name: "Conversions" });

beforeEach(async () => {
  HTMLElement.prototype.scrollIntoView = vi.fn();
  vi.useFakeTimers();
  window.localStorage.clear();
  render(<App />);
  await act(async () => {});
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("the start screen waits for what is stored", () => {
  it.each([
    ["load_settings", {}, "load_history", stored],
    ["load_history", stored, "load_settings", {}],
  ])("is not drawn after %s alone, then comes at once with the glow and the list", async (first, one, second, other) => {
    await act(async () => mocks.answers[first].resolve(one));
    expect([start(), recent(), list()]).toEqual([null, null, null]);

    await act(async () => mocks.answers[second].resolve(other));
    expect(start()).toBeTruthy();
    expect(light()).toBeTruthy();
    expect(recent()).toBeNull();
    expect(list()).toBeTruthy();
  });

  it("opens Conversions on the left sidebar with a single history entry while showing the start canvas and glow", async () => {
    await act(async () => mocks.answers.load_settings.resolve({ firstLightSeen: true }));
    await act(async () => mocks.answers.load_history.resolve([stored[0]]));
    expect(start()).toBeTruthy();
    expect(light()).toBeTruthy();
    expect(recent()).toBeNull();
    expect(list()).toBeTruthy();
  });

  it("waits half a second for a history that is slow to read, which then opens the list", async () => {
    await act(async () => mocks.answers.load_settings.resolve({}));
    await act(async () => vi.advanceTimersByTimeAsync(499));
    expect(start()).toBeNull();
    await act(async () => vi.advanceTimersByTimeAsync(1));
    expect(start()).toBeTruthy();
    expect(list()).toBeNull();
    await act(async () => mocks.answers.load_history.resolve(stored));
    expect(recent()).toBeNull();
    expect(list()).toBeTruthy();
  });

  it("comes without a list when neither can be read", async () => {
    await act(async () => mocks.answers.load_history.reject(new Error("unreadable")));
    await act(async () => mocks.answers.load_settings.reject(new Error("unreadable")));
    expect(start()).toBeTruthy();
    expect(recent()).toBeNull();
    expect(list()).toBeNull();
  });

  it("alerts when history cannot be read while still showing the start screen", async () => {
    await act(async () =>
      mocks.answers.load_history.reject({
        kind: "app-file-failed",
        message: "unreadable",
        fields: { path: "/config/history.json", detail: "unreadable" },
      }),
    );
    await act(async () => mocks.answers.load_settings.resolve({}));
    expect(start()).toBeTruthy();
    expect(recent()).toBeNull();
    expect(screen.getByRole("alert")).toBeTruthy();
  });
});
