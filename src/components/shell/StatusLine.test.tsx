import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import { COMMAND_APP_INFO } from "../../ipc.generated";
import { detectPlatform, loadAppInfo, setPlatform } from "../../platform";
import type { StatusWord } from "../../status";
import { StatusLine } from "./StatusLine";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

async function renderLine(word: StatusWord = "ready", lang: Lang = "en", info: object | null = { version: "0.1.0", platform: "windows" }) {
  invoke.mockImplementation((command: string) =>
    command === COMMAND_APP_INFO && info ? Promise.resolve(info) : Promise.reject(new Error("no host")),
  );
  await loadAppInfo();
  const onAbout = vi.fn();
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <StatusLine word={word} onAbout={onAbout} />
    </I18nContext.Provider>,
  );
  return onAbout;
}

afterEach(() => {
  cleanup();
  setPlatform(detectPlatform(navigator.userAgent));
});

describe("StatusLine", () => {
  it("is the status footer region", async () => {
    await renderLine();
    const footer = screen.getByRole("contentinfo", { name: "Status" });
    expect(footer.getAttribute("data-region")).toBe("status");
  });

  it.each([
    ["ready", "Ready"],
    ["reading", "Reading"],
    ["converting", "Converting"],
    ["checking", "Checking"],
    ["done", "Done"],
    ["stopped", "Stopped"],
    ["failed", "Failed"],
  ] as const)("says %s as %s", async (word, text) => {
    await renderLine(word);
    const item = screen.getByText(text);
    expect(item.getAttribute("data-status")).toBe(word);
    expect(item.tagName).toBe("SPAN");
  });

  it("says where it runs in the words of the platform the host reported", async () => {
    await renderLine("ready", "en", { version: "0.1.0", platform: "windows" });
    expect(screen.getByText(/Runs on this PC/)).toBeTruthy();
    cleanup();
    await renderLine("ready", "en", { version: "0.1.0", platform: "linux" });
    expect(screen.getByText(/Runs on this computer/)).toBeTruthy();
    expect(screen.queryByText(/PC/)).toBeNull();
    cleanup();
    await renderLine("ready", "en", { version: "0.1.0", platform: "macos" });
    expect(screen.getByText(/Runs on this computer/)).toBeTruthy();
  });

  it("orders the state word, the gap, the platform sentence and the version", async () => {
    await renderLine();
    const footer = screen.getByRole("contentinfo");
    const items = [...footer.querySelectorAll<HTMLElement>(".status__item, .status__gap")];
    expect(items.map((item) => (item.className === "status__gap" ? "gap" : item.textContent))).toEqual([
      "Ready",
      "gap",
      "Runs on this PCIqleb’s own code contains no networking. Network folders still work.",
      "0.1.0",
    ]);
    expect(items[2].tagName).toBe("SPAN");
    expect(items[2].tabIndex).toBe(0);
  });

  it("opens About from the version and names the button that asked", async () => {
    const onAbout = await renderLine();
    const version = screen.getByRole("button", { name: "Iqleb 0.1.0" });
    expect(version.textContent).toBe("0.1.0");
    expect(version.firstElementChild?.getAttribute("dir")).toBe("ltr");
    fireEvent.click(version);
    expect(onAbout).toHaveBeenCalledWith(version);
  });

  it("adds the release date to the version's name when the host knows it", async () => {
    await renderLine("ready", "en", { version: "0.1.0", platform: "linux", releaseDate: "2026-11-30" });
    expect(screen.getByRole("button", { name: "Iqleb 0.1.0, released 30 November 2026" }).textContent).toBe("0.1.0");
  });

  it("marks an old copy with a glyph and says so in the version's name and tooltip", async () => {
    invoke.mockImplementation(() => Promise.resolve({ version: "0.1.0", platform: "linux" }));
    await loadAppInfo();
    render(
      <I18nContext.Provider value={makeTranslator("en")}>
        <StatusLine word="ready" outdated onAbout={vi.fn()} />
      </I18nContext.Provider>,
    );
    const version = screen.getByRole("button", { name: "Iqleb 0.1.0. A newer version may be available." });
    expect(version.querySelector(".icon")?.getAttribute("aria-hidden")).toBe("true");
    vi.useFakeTimers();
    try {
      fireEvent.mouseEnter(version);
      act(() => {
        vi.advanceTimersByTime(250);
      });
      expect(document.querySelector(".tooltip")?.textContent).toBe(version.getAttribute("aria-label"));
    } finally {
      vi.useRealTimers();
    }
  });

  it("writes the release date in the language of the interface", async () => {
    await renderLine("ready", "ar", { version: "0.6.2", platform: "linux", releaseDate: "2027-05-12" });
    expect(screen.getByRole("button").getAttribute("aria-label")).toBe("إقلب \u20660.6.2\u2069، صدر في 12 مايو 2027");
    cleanup();
    await renderLine("ready", "fr", { version: "0.6.2", platform: "linux", releaseDate: "2027-05-12" });
    expect(screen.getByRole("button", { name: "Iqleb 0.6.2, publié le 12 mai 2027" })).toBeTruthy();
    cleanup();
    await renderLine("ready", "en", { version: "0.6.2", platform: "linux", releaseDate: "soon" });
    expect(screen.getByRole("button", { name: "Iqleb 0.6.2, released soon" })).toBeTruthy();
  });

  it.each([
    ["ready", "en", "Nothing is converting"],
    ["ready", "ar", "لا يجري أي تحويل"],
    ["converting", "en", "A conversion is running"],
    ["stopped", "en", "The conversion was stopped"],
  ] as const)("explains %s in a tooltip (%s)", async (word, lang, title) => {
    await renderLine(word, lang);
    vi.useFakeTimers();
    try {
      fireEvent.mouseEnter(screen.getByRole("contentinfo").querySelector("[data-status]")!);
      act(() => {
        vi.advanceTimersByTime(250);
      });
      expect(document.querySelector(".tooltip")?.textContent).toBe(title);
    } finally {
      vi.useRealTimers();
    }
  });

  it("shows no version when the host did not answer", async () => {
    await renderLine("ready", "en", null);
    expect(screen.queryByRole("button")).toBeNull();
    expect(screen.getByText("Ready")).toBeTruthy();
  });

  it("keeps the platform the browser reports when the host names an unknown one", async () => {
    setPlatform("linux");
    await renderLine("ready", "en", { version: "0.1.0", platform: "plan9" });
    expect(screen.getByText(/Runs on this computer/)).toBeTruthy();
  });

  it("is translated", async () => {
    await renderLine("done", "ar");
    expect(screen.getByRole("contentinfo").getAttribute("aria-label")).toBe(makeTranslator("ar")("statusLabel"));
    expect(screen.getByText(makeTranslator("ar")("statusDone"))).toBeTruthy();
  });
});
