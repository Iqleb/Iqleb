import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), takeLaunchPaths: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));
vi.mock("./launchPaths", () => ({ takeLaunchPaths: mocks.takeLaunchPaths }));

import App from "./App";
import { COMMAND_APP_INFO, COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "./ipc.generated";
import { loadAppInfo } from "./platform";
import { inspection } from "./testing/inspection";

const BANNER = { name: "What’s new in Iqleb 0.1.0" };

const recorded = () =>
  mocks.invoke.mock.calls.filter(([command, args]) => command === COMMAND_SAVE_SETTINGS && "lastSeenVersion" in args.patch);

function start(paths: string[]) {
  mocks.invoke.mockReset();
  mocks.takeLaunchPaths.mockResolvedValue(paths);
  mocks.invoke.mockImplementation((command: string) => {
    if (command === COMMAND_LOAD_SETTINGS) return Promise.resolve({ lastSeenVersion: "0.0.9" });
    if (command === "inspect_file") return Promise.resolve(inspection({}));
    return Promise.resolve(null);
  });
  render(<App />);
}

beforeAll(async () => {
  mocks.invoke.mockImplementation((command: string) =>
    Promise.resolve(command === COMMAND_APP_INFO ? { version: "0.1.0", platform: "linux" } : null),
  );
  await loadAppInfo();
});
afterEach(cleanup);

describe("App what's new", () => {
  it("shows the banner and records the version on a start without a file", async () => {
    start([]);
    expect(await screen.findByRole("region", BANNER)).toBeTruthy();
    await waitFor(() => expect(recorded()).not.toHaveLength(0));
  });

  it("leaves the banner unrecorded on a start into a file", async () => {
    start(["/data/report.csv"]);
    await waitFor(() => expect(mocks.invoke.mock.calls.some(([command]) => command === "inspect_file")).toBe(true));
    await waitFor(() => expect(screen.queryByRole("status", { name: /Reading/ })).toBeNull());
    expect(screen.queryByRole("region", BANNER)).toBeNull();
    expect(recorded()).toHaveLength(0);
  });
});
