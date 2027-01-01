import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import { detectPlatform, setPlatform } from "../../platform";
import { TopBar } from "./TopBar";

const t = makeTranslator("en");

function renderBar(over: { onNew?: (() => void) | null; maximized?: boolean; help?: boolean } = {}) {
  const onHelp = vi.fn();
  const onStart = vi.fn();
  const onSearch = vi.fn();
  const onToggle = vi.fn();
  const onNew = over.onNew === undefined ? vi.fn() : over.onNew;
  const view = render(
    <I18nContext.Provider value={t}>
      <TopBar
        maximized={over.maximized ?? false}
        onStart={onStart}
        onNew={onNew}
        onSearch={onSearch}
        help={{ open: over.help ?? false, onToggle: onHelp }}
        settings={{ open: false, onToggle }}
      />
    </I18nContext.Provider>,
  );
  return { ...view, onHelp, onNew, onSearch, onStart, onToggle };
}

afterEach(() => {
  cleanup();
  setPlatform(detectPlatform(navigator.userAgent));
});

describe("TopBar", () => {
  it("is the banner region", () => {
    renderBar();
    expect(screen.getByRole("banner").getAttribute("data-region")).toBe("topbar");
  });

  it("makes the mark the button back to the start screen", () => {
    const { onStart, onNew } = renderBar();
    const mark = screen.getByRole("button", { name: "Iqleb: back to the start screen" }) as HTMLButtonElement;
    expect(mark.className).toBe("topbar__logo");
    expect(mark.parentElement?.className).toBe("tooltip-anchor");
    expect(mark.querySelector("svg.logo")?.getAttribute("aria-hidden")).toBe("true");
    expect(screen.queryByRole("img")).toBeNull();
    fireEvent.click(mark);
    expect(onStart).toHaveBeenCalledOnce();
    expect(onNew).not.toHaveBeenCalled();
  });

  it("keeps the mark enabled when there is nothing to reset", () => {
    const { onStart } = renderBar({ onNew: null });
    const mark = screen.getByRole("button", { name: "Iqleb: back to the start screen" }) as HTMLButtonElement;
    expect(mark.disabled).toBe(false);
    fireEvent.click(mark);
    expect(onStart).toHaveBeenCalledOnce();
  });

  it("shows Start screen as the mark's tooltip", () => {
    vi.useFakeTimers();
    try {
      renderBar();
      fireEvent.mouseEnter(screen.getByRole("button", { name: "Iqleb: back to the start screen" }).parentElement!);
      act(() => {
        vi.advanceTimersByTime(250);
      });
      expect(document.querySelector(".tooltip")?.textContent).toBe("Start screen");
    } finally {
      vi.useRealTimers();
    }
  });

  it.each([
    ["ar", "شاشة البداية", "إقلب: العودة إلى شاشة البداية"],
    ["es", "Pantalla de inicio", "Iqleb: volver a la pantalla de inicio"],
    ["fr", "Écran d’accueil", "Iqleb : revenir à l’écran d’accueil"],
  ] as const)("names the mark in %s", (lang, tip, name) => {
    const said = makeTranslator(lang);
    expect(said("startScreen")).toBe(tip);
    expect(said("startScreenName")).toBe(name);
  });

  it("orders logo, New conversion, the search field, its icon, Help, Settings and the window controls", () => {
    setPlatform("windows");
    renderBar();
    expect(screen.getAllByRole("button").map((button) => button.getAttribute("aria-label") ?? button.textContent)).toEqual([
      "Iqleb: back to the start screen",
      "New conversion",
      t("searchPlaceholder"),
      t("searchPlaceholder"),
      "Help",
      "Settings",
      "Minimize",
      "Maximize",
      "Close",
    ]);
  });

  it("drags the window from the bar and its empty stretch, never from a control", () => {
    const { container } = renderBar();
    const drag = [...container.querySelectorAll("[data-tauri-drag-region]")];
    expect(drag.map((element) => element.className)).toEqual(["topbar", "topbar__drag"]);
    expect(container.querySelector("button[data-tauri-drag-region], button [data-tauri-drag-region]")).toBeNull();
    expect(container.querySelector(".topbar__logo")!.closest("[data-tauri-drag-region]")).toBe(container.querySelector(".topbar"));
  });

  it("starts a new conversion", () => {
    const { onNew } = renderBar();
    const button = screen.getByRole("button", { name: "New conversion" });
    expect(button.getAttribute("data-action")).toBe("newConversion");
    fireEvent.click(button);
    expect(onNew).toHaveBeenCalledOnce();
  });

  it("leaves New conversion out when there is nothing to reset and never disables it", () => {
    renderBar({ onNew: null });
    expect(screen.queryByRole("button", { name: "New conversion" })).toBeNull();
    cleanup();
    renderBar();
    expect((screen.getByRole("button", { name: "New conversion" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("toggles Help and shows whether its panel is open", () => {
    const { onHelp } = renderBar();
    const help = screen.getByRole("button", { name: "Help" });
    expect(help.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(help);
    expect(onHelp).toHaveBeenCalledOnce();
    cleanup();
    renderBar({ help: true });
    expect(screen.getByRole("button", { name: "Help" }).getAttribute("aria-pressed")).toBe("true");
  });

  it("opens the search from the field and from the icon that replaces it in a narrow window", () => {
    const { container, onSearch } = renderBar();
    const [field, icon] = screen.getAllByRole("button", { name: t("searchPlaceholder") });
    expect(field.className).toBe("topbar__search");
    expect(field.textContent).toBe(t("searchPlaceholder"));
    expect(icon.className).toBe("iconbtn topbar__search-icon");
    for (const button of [field, icon]) {
      expect(button.getAttribute("aria-haspopup")).toBe("dialog");
      expect(button.getAttribute("data-action")).toBe("search");
      fireEvent.click(button);
    }
    expect(onSearch).toHaveBeenCalledTimes(2);
    expect(container.querySelector("kbd")).toBeNull();
  });

  it("shows the restore glyph when maximized", () => {
    setPlatform("linux");
    renderBar({ maximized: true });
    expect(screen.getByRole("button", { name: "Restore" })).toBeTruthy();
  });

  it("leaves the window controls to the system on macOS", () => {
    setPlatform("macos");
    renderBar();
    expect(screen.queryByRole("group", { name: "Window" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Close" })).toBeNull();
    expect(screen.getByRole("button", { name: "Help" }).getAttribute("aria-keyshortcuts")).toBe("F1");
  });
});
