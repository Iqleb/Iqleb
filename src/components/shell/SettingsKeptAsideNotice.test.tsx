import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { inspection } from "../../testing/inspection";
import { MESSAGES } from "../../i18n";

const mocks = vi.hoisted(() => ({ settings: {} as Record<string, unknown>, saves: 0 }));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string) => {
    if (command === "save_settings") mocks.saves += 1;
    if (command === "inspect_file") return Promise.resolve(inspection({}));
    return Promise.resolve(command === "load_settings" ? mocks.settings : null);
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: () => Promise.resolve(["/d/orders.csv"]) }));

import App from "../../App";

const KEPT = "C:\\Users\\u\\AppData\\Roaming\\iqleb\\settings.json.corrupt";
const SENTENCE = `Your saved settings couldn’t be read, so Iqleb started with the defaults and kept the unreadable file as '${KEPT}'.`;

beforeEach(() => {
  mocks.saves = 0;
  window.localStorage.clear();
  window.localStorage.setItem("iqleb.language", "en");
});

afterEach(cleanup);

describe("settings kept aside notice", () => {
  const status = () => screen.getByRole("contentinfo", { name: "Status" });
  const times = (text: string | null) => (text ?? "").split(SENTENCE).length - 1;

  it("names the kept copy once in the status line and goes away when dismissed", async () => {
    mocks.settings = { settingsKeptAside: KEPT };
    const { container } = render(<App />);
    await waitFor(() => expect(times(status().textContent)).toBe(1));
    expect(times(container.textContent)).toBe(1);
    expect(status().querySelector("p")?.textContent).toBe(`Warning: ${SENTENCE}`);
    expect(container.querySelector(".notice")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(container.textContent).not.toContain(SENTENCE);
    expect(screen.queryByRole("button", { name: "Dismiss" })).toBeNull();
    expect(status().contains(document.activeElement)).toBe(true);
  });

  it("stays in the status line, outside the stage, while a file is open", async () => {
    mocks.settings = { settingsKeptAside: KEPT };
    const { container } = render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Open files" }));
    await waitFor(() => expect(container.querySelector(".filestage")).toBeTruthy());
    expect(times(status().textContent)).toBe(1);
    expect(times(container.textContent)).toBe(1);
    expect(container.querySelector("main .notice")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(container.textContent).not.toContain(SENTENCE);
    expect(container.querySelector(".filestage")).toBeTruthy();
  });

  it.each([
    ["a clean first run", {}],
    ["a valid file", { theme: "dark", language: "en" }],
  ])("is not shown on %s", async (_, settings) => {
    mocks.settings = settings;
    const { container } = render(<App />);
    await waitFor(() => expect(mocks.saves).toBeGreaterThan(0));
    expect(container.textContent).not.toContain("couldn’t be read");
  });

  it("isolates the path in Arabic", () => {
    expect(MESSAGES.ar.settingsKeptAside).toContain("'\u2066{path}\u2069'");
  });
});
