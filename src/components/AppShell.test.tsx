import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../hooks/useI18n";
import { makeTranslator } from "../i18n";
import type { RunRow } from "../sessions/runRows";
import type { Phase } from "../state";
import { settingsControl } from "../testing/settingsControl";
import { AppShell } from "./AppShell";

const resized = vi.hoisted(() => ({ current: () => {} }));
const appWindow = vi.hoisted(() => ({
  setTitle: vi.fn(() => Promise.resolve()),
  isMaximized: vi.fn(() => Promise.resolve(false)),
  onResized: vi.fn((listener: () => void) => {
    resized.current = listener;
    return Promise.resolve(() => {});
  }),
}));

vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => appWindow }));

const t = makeTranslator("en");
const idle = { name: "idle" } as Phase;
const ready = { name: "ready" } as Phase;
const converting = { name: "converting" } as Phase;
const onOpen = vi.fn();
const onNew = vi.fn();
const onOpenFolder = vi.fn();

function renderShell(phase: Phase, dragging = false, setLang = vi.fn(), dragPaths: string[] = []) {
  return render(
    <I18nContext.Provider value={t}>
      <AppShell
        phase={phase}
        dragging={dragging}
        dragPaths={dragPaths}
        settings={settingsControl({ setLang })}
        onOpen={onOpen}
        onOpenFolder={onOpenFolder}
        onNew={onNew}
      >
        {null}
      </AppShell>
    </I18nContext.Provider>,
  );
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("AppShell", () => {
  it("frames the stage with a top bar and a status line", () => {
    const { container } = renderShell(idle);
    const title = screen.getByRole("heading", { level: 1 });
    expect(title.textContent).toBe("Iqleb");
    expect(title.className).toBe("visually-hidden");
    const frame = container.querySelector(".frame")!;
    expect([...frame.children].slice(0, 3).map((child) => child.tagName)).toEqual(["HEADER", "DIV", "FOOTER"]);
    expect([...container.querySelectorAll("[data-region]")].map((region) => region.getAttribute("data-region"))).toEqual([
      "topbar",
      "stage",
      "status",
    ]);
    expect(container.querySelector(".frame__body")!.children).toHaveLength(1);
    expect(screen.queryAllByRole("combobox")).toHaveLength(0);
  });

  it("offers New conversion only once there is something to reset", () => {
    renderShell(idle);
    expect(screen.queryByRole("button", { name: t("newConversion") })).toBeNull();
    cleanup();
    renderShell(ready);
    fireEvent.click(screen.getByRole("button", { name: t("newConversion") }));
    expect(onNew).toHaveBeenCalledOnce();
  });

  it("opens Help from the bar and from F1, and hands focus back to the Help button", () => {
    renderShell(idle);
    const help = screen.getByRole("button", { name: t("help") });
    fireEvent.keyDown(window, { key: "F1", code: "F1" });
    expect(screen.getByRole("complementary", { name: t("helpTitle") })).toBeTruthy();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(help.getAttribute("aria-pressed")).toBe("true");
    expect(document.activeElement).toBe(screen.getByRole("tab", { name: t("helpTabStart") }));
    fireEvent.keyDown(window, { key: "Escape", code: "Escape" });
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(document.activeElement).toBe(help);
    fireEvent.click(help);
    expect(screen.getByRole("complementary", { name: t("helpTitle") })).toBeTruthy();
    fireEvent.click(help);
    expect(screen.queryByRole("complementary")).toBeNull();
  });

  it("puts Help in the place of Settings, never beside it", () => {
    renderShell(idle);
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    fireEvent.keyDown(window, { key: "F1", code: "F1" });
    expect(screen.getAllByRole("complementary")).toHaveLength(1);
    expect(screen.getByRole("button", { name: t("settings") }).getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    expect(screen.getByRole("complementary", { name: t("settings") })).toBeTruthy();
    expect(screen.getByRole("button", { name: t("help") }).getAttribute("aria-pressed")).toBe("false");
  });

  it("opens About as a page of the Settings panel and hands focus back to its row", () => {
    renderShell(idle);
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    fireEvent.click(screen.getByRole("button", { name: t("aboutTitle") }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("complementary", { name: t("settingsPage", { page: t("aboutTitle") }) })).toBeTruthy();
    expect(screen.getByRole("heading", { level: 2, name: t("aboutTitle") })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: t("settingsBack") }));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("aboutTitle") }));
    expect(screen.getByRole("complementary", { name: t("settings") })).toBeTruthy();
  });

  it("toggles the Settings panel with Ctrl+, and ignores the key held down", () => {
    renderShell(idle);
    fireEvent.keyDown(window, { key: ",", code: "Comma", ctrlKey: true });
    fireEvent.keyDown(window, { key: ",", code: "Comma", ctrlKey: true, repeat: true });
    expect(screen.getByRole("complementary", { name: t("settings") })).toBeTruthy();
    fireEvent.keyDown(window, { key: "\u0648", code: "Comma", ctrlKey: true });
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("settings") }));
  });

  it("opens a file with Ctrl+O unless work is running", () => {
    renderShell(ready);
    fireEvent.keyDown(window, { key: "o", code: "KeyO", ctrlKey: true });
    expect(onOpen).toHaveBeenCalledOnce();
    cleanup();
    renderShell(converting);
    fireEvent.keyDown(window, { key: "o", code: "KeyO", ctrlKey: true });
    expect(onOpen).toHaveBeenCalledOnce();
  });

  it("moves between the regions with F6 and Shift+F6", () => {
    renderShell(ready);
    fireEvent.keyDown(window, { key: "F6", code: "F6" });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("startScreenName") }));
    fireEvent.keyDown(window, { key: "F6", code: "F6" });
    expect(document.activeElement).toBe(screen.getByRole("main"));
    fireEvent.keyDown(window, { key: "F6", code: "F6", shiftKey: true });
    expect(screen.getByRole("banner").contains(document.activeElement)).toBe(true);
    fireEvent.keyDown(window, { key: "F6", code: "F6", shiftKey: true });
    expect(screen.getByRole("contentinfo").contains(document.activeElement)).toBe(true);
  });

  it("names the window after the open file", () => {
    renderShell({ name: "ready", path: "/data/orders.csv" } as Phase);
    expect(appWindow.setTitle).toHaveBeenLastCalledWith("orders.csv \u2014 Iqleb");
    cleanup();
    renderShell(idle);
    expect(appWindow.setTitle).toHaveBeenLastCalledWith("Iqleb");
  });

  it("marks the frame while the window is maximized", async () => {
    appWindow.isMaximized.mockResolvedValue(true);
    const { container } = renderShell(idle);
    await waitFor(() => expect(container.querySelector(".frame")!.getAttribute("data-maximized")).toBe("true"));
    expect(screen.getByRole("button", { name: t("windowRestore") })).toBeTruthy();
    appWindow.isMaximized.mockResolvedValue(false);
    act(() => resized.current());
    await waitFor(() => expect(container.querySelector(".frame")!.getAttribute("data-maximized")).toBe("false"));
  });

  it("puts the title first inside the main landmark", () => {
    renderShell(idle);
    const main = screen.getByRole("main");
    expect(main.firstElementChild).toBe(screen.getByRole("heading", { level: 1 }));
  });

  it("adds nothing a loaded screen's selectors could match", () => {
    const { container } = renderShell(ready);
    expect(
      container.querySelector(
        ".primary, .ghost, .error, table, h2, .check, .advanced, [role=alert], [role=status], [role=progressbar]",
      ),
    ).toBeNull();
  });

  it("shows the start screen only while nothing is open", () => {
    renderShell(idle);
    expect(screen.getByRole("heading", { level: 2, name: t("startTitle") })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: t("startOpenFiles") }));
    expect(onOpen).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole("button", { name: t("startOpenFolder") }));
    expect(onOpenFolder).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole("button", { name: t("startFormats") }));
    expect(screen.getByRole("complementary", { name: t("helpTitle") })).toBeTruthy();
    expect(screen.getByRole("tab", { name: t("helpTabFormats") }).getAttribute("aria-selected")).toBe("true");
    cleanup();
    renderShell(ready);
    expect(screen.queryByRole("heading", { level: 2 })).toBeNull();
  });

  it("opens a folder with its registered key unless the app is busy", () => {
    renderShell(idle);
    fireEvent.keyDown(window, { key: "O", code: "KeyO", ctrlKey: true, shiftKey: true });
    expect(onOpenFolder).toHaveBeenCalledOnce();
    cleanup();
    renderShell(converting);
    fireEvent.keyDown(window, { key: "O", code: "KeyO", ctrlKey: true, shiftKey: true });
    expect(onOpenFolder).toHaveBeenCalledOnce();
  });

  it("keeps the settings button in the top bar, out of the scrolling workspace", () => {
    renderShell(ready);
    const gear = screen.getByRole("button", { name: t("settings") });
    expect(screen.getByRole("banner").contains(gear)).toBe(true);
    expect(screen.getByRole("main").contains(gear)).toBe(false);
  });

  it("rings the stage and names what is dragged over the start screen", () => {
    const { container } = renderShell(idle, true, vi.fn(), ["/data/orders.csv"]);
    expect(container.querySelector(".stage")!.hasAttribute("data-drop")).toBe(true);
    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("Drop to open orders.csv");
    expect(container.querySelector("[data-drag-heading]")!.textContent).toBe("Drop to open orders.csv");
    expect(container.querySelector(".start")!.hasAttribute("data-dragging")).toBe(true);
  });

  it("rings a loaded stage and announces the heading", () => {
    const { container } = renderShell(ready, true, vi.fn(), ["/a/one.csv", "/a/two.csv"]);
    expect(container.querySelector(".stage")!.hasAttribute("data-drop")).toBe(true);
    const live = container.querySelector("[data-drag-heading]")!;
    expect(live.getAttribute("aria-live")).toBe("polite");
    expect(live.textContent).toBe("Drop to open 2 files");
  });

  it("shows no ring while busy and announces the wait sentence once", () => {
    const view = renderShell(converting, true, vi.fn(), ["/a/one.csv"]);
    const live = view.container.querySelector("[data-drag-heading]")!;
    const text = live.firstChild;
    expect(view.container.querySelector(".stage")!.hasAttribute("data-drop")).toBe(false);
    expect(live.textContent).toBe(t("dropVeilBusy"));
    view.rerender(
      <I18nContext.Provider value={t}>
        <AppShell
          phase={converting}
          dragging
          dragPaths={["/a/one.csv"]}
          settings={settingsControl()}
          onOpen={onOpen}
          onOpenFolder={onOpenFolder}
          onNew={onNew}
        >
          {null}
        </AppShell>
      </I18nContext.Provider>,
    );
    expect(live.firstChild).toBe(text);
  });

  it("clears the heading when the drag ends", () => {
    const { container } = renderShell(idle);
    expect(container.querySelector(".stage")!.hasAttribute("data-drop")).toBe(false);
    expect(container.querySelector("[data-drag-heading]")!.textContent).toBe("");
    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe(t("startTitle"));
  });

  it("reports a language chosen on the Appearance page", () => {
    const setLang = vi.fn();
    renderShell(idle, false, setLang);
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    fireEvent.click(screen.getByRole("button", { name: /^Appearance and language/ }));
    fireEvent.change(screen.getByRole("combobox", { name: t("language") }), { target: { value: "ar" } });
    expect(setLang).toHaveBeenCalledWith("ar");
  });

  it("announces a conversion that ends while another is on screen, and not the one on screen", () => {
    const run = (id: string, status: RunRow["status"], selected: boolean): RunRow => ({
      id,
      name: `${id}.csv`,
      to: "parquet",
      status,
      failures: false,
      at: 0,
      selected,
      conversionId: id,
      entry: null,
    });
    const shell = (rows: RunRow[]) => (
      <I18nContext.Provider value={t}>
        <AppShell
          phase={ready}
          dragging={false}
          settings={settingsControl()}
          onOpen={onOpen}
          onOpenFolder={onOpenFolder}
          onNew={onNew}
          runs={{ rows, openId: "open", now: 0, open: false, onToggle: vi.fn(), onSelect: vi.fn(), onClear: vi.fn() }}
        >
          {null}
        </AppShell>
      </I18nContext.Provider>
    );
    const { container, rerender } = render(shell([run("here", "converting", true), run("there", "converting", false)]));
    const live = () => container.querySelector("p[aria-live]:not([data-opened-file], [data-drag-heading])")!.textContent;
    expect(live()).toBe("");
    rerender(shell([run("here", "done", true), run("there", "converting", false)]));
    expect(live()).toBe("");
    rerender(shell([run("here", "done", true), run("there", "failed", false)]));
    expect(live()).toBe("there.csv · Failed");
  });
});
