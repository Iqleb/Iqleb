import { describe, expect, it, vi } from "vitest";
import { buildAgeReminder, isStaleRelease } from "./buildAge";
import { COMMAND_APP_INFO } from "./ipc.generated";
import { loadAppInfo } from "./platform";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const DAY_MS = 86_400_000;
const after = (days: number) => Date.UTC(2026, 0, 1) + days * DAY_MS;
const url = "https://example.test/releases";

async function host(info: object | null) {
  invoke.mockImplementation((command: string) => (command === COMMAND_APP_INFO ? Promise.resolve(info) : Promise.reject(new Error("no host"))));
  await loadAppInfo();
}

describe("isStaleRelease", () => {
  it("turns stale when more than 120 UTC days have passed", () => {
    expect(isStaleRelease("2026-01-01", after(120))).toBe(false);
    expect(isStaleRelease("2026-01-01", after(121) - 1)).toBe(false);
    expect(isStaleRelease("2026-01-01", after(121))).toBe(true);
  });

  it.each([undefined, "", "soon", "2026-1-1", "2026-02-30", "2026-13-01", "2026-01-01T00:00:00Z", " 2026-01-01"])("says nothing for the date %j", (date) => {
    expect(isStaleRelease(date, after(1000))).toBe(false);
  });

  it("says nothing for a date in the future", () => {
    expect(isStaleRelease("2027-01-01", after(0))).toBe(false);
  });
});

describe("buildAgeReminder", () => {
  const old = { version: "0.4.2", releaseDate: "2026-01-01", platform: "linux", installKind: "deb", updatePageUrl: url };

  it("shows for an old copy until that version is dismissed", async () => {
    await host(old);
    expect(buildAgeReminder(after(121), null)).toBe(true);
    expect(buildAgeReminder(after(121), "0.4.1")).toBe(true);
    expect(buildAgeReminder(after(121), "0.4.2")).toBe(false);
  });

  it.each([
    ["a Microsoft Store copy", { ...old, installKind: "microsoft-store" }],
    ["a copy with no update page", { ...old, updatePageUrl: undefined }],
    ["a host that did not answer", null],
  ])("never shows for %s", async (_, info) => {
    await host(info);
    expect(buildAgeReminder(after(1000), null)).toBe(false);
  });
});
