import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), openDialog: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: mocks.openDialog }));

import App from "./App";
import { makeTranslator } from "./i18n";
import { COMMAND_LOAD_HISTORY, COMMAND_LOAD_SETTINGS, COMMAND_PLAN_FOLDER } from "./ipc.generated";
import { PLAN } from "./testing/folderPlan";
import { historyEntry } from "./testing/sessionFixtures";

const t = makeTranslator("en");
const FIRST_DAY = new Date(2026, 11, 30, 10).getTime();
const NEXT_DAY = new Date(2026, 11, 31, 10).getTime();

const days = () => [...document.querySelectorAll(".runlist__day")].map((heading) => heading.textContent);

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(FIRST_DAY);
  Element.prototype.scrollIntoView = vi.fn();
  mocks.openDialog.mockResolvedValue("/d/shoot");
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string) => {
    if (command === COMMAND_LOAD_SETTINGS) return Promise.resolve({});
    if (command === COMMAND_LOAD_HISTORY) return Promise.resolve([historyEntry({ finishedAt: FIRST_DAY })]);
    if (command === COMMAND_PLAN_FOLDER) return Promise.resolve(PLAN);
    return Promise.resolve(null);
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

async function startOnTheFirstDay() {
  render(<App />);
  await waitFor(() => expect(days()).toEqual([t("dayToday")]));
}

describe("the dates in the run list of a window that stays open", () => {
  it("files what is opened the next day under Today", async () => {
    await startOnTheFirstDay();
    vi.setSystemTime(NEXT_DAY);

    fireEvent.click(screen.getByRole("button", { name: t("startOpenFolder") }));

    await waitFor(() => expect(days()).toEqual([t("dayToday"), t("dayYesterday")]));
  });

  it.each([
    ["the window gets the focus", () => window.dispatchEvent(new Event("focus"))],
    ["the window is shown again", () => document.dispatchEvent(new Event("visibilitychange"))],
  ])("moves an entry to Yesterday when %s the next day", async (_case, happen) => {
    await startOnTheFirstDay();
    vi.setSystemTime(NEXT_DAY);

    act(() => void happen());

    await waitFor(() => expect(days()).toEqual([t("dayYesterday")]));
  });
});
