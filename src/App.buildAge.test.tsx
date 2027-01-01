import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));
vi.mock("./launchPaths", () => ({ takeLaunchPaths: () => Promise.resolve([]) }));

import App from "./App";
import { makeTranslator } from "./i18n";
import { COMMAND_APP_INFO, COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "./ipc.generated";
import { loadAppInfo } from "./platform";

const t = makeTranslator("en");
const info = { version: "0.1.0", platform: "linux", installKind: "deb", releaseDate: "2026-01-01", updatePageUrl: "https://example.test/releases" };
const version = () => screen.getByRole("button", { name: /^Iqleb 0\.1\.0/ });
const marked = () => version().querySelector(".icon") !== null;

function start(settings: object) {
  mocks.invoke.mockImplementation((command: string) =>
    Promise.resolve(command === COMMAND_LOAD_SETTINGS ? { firstLightSeen: true, lastSeenVersion: "0.1.0", ...settings } : null),
  );
  render(<App />);
}

const loaded = () => waitFor(() => expect(mocks.invoke.mock.calls.some(([command]) => command === COMMAND_SAVE_SETTINGS)).toBe(true));

beforeAll(async () => {
  mocks.invoke.mockImplementation((command: string) => Promise.resolve(command === COMMAND_APP_INFO ? info : null));
  await loadAppInfo();
});
beforeEach(() => vi.spyOn(Date, "now").mockReturnValue(Date.UTC(2026, 5, 1)));
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  mocks.invoke.mockReset();
});

describe("App age reminder", () => {
  it("marks an old copy, and Dismiss in About removes the reminder and saves the version", async () => {
    start({});
    await waitFor(() => expect(marked()).toBe(true));
    fireEvent.click(version());
    fireEvent.click(await screen.findByRole("button", { name: t("aboutBuildAgeDismiss") }));
    expect(screen.queryByText(t("aboutBuildAge"))).toBeNull();
    expect(marked()).toBe(false);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("updateCheck") }));
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_SAVE_SETTINGS, { patch: { buildAgeDismissedFor: "0.1.0" } });
  });

  it("stays dismissed for the version it was dismissed for", async () => {
    start({ buildAgeDismissedFor: "0.1.0" });
    await loaded();
    expect(marked()).toBe(false);
  });

  it("comes back for another version", async () => {
    start({ buildAgeDismissedFor: "0.0.9" });
    await waitFor(() => expect(marked()).toBe(true));
  });
});
