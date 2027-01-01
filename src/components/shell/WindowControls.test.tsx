import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import { WindowControls } from "./WindowControls";

const appWindow = vi.hoisted(() => ({
  minimize: vi.fn(() => Promise.resolve()),
  toggleMaximize: vi.fn(() => Promise.resolve()),
  close: vi.fn(() => Promise.resolve()),
}));

vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => appWindow }));

const t = makeTranslator("en");

function renderControls(maximized = false) {
  render(
    <I18nContext.Provider value={t}>
      <WindowControls maximized={maximized} />
    </I18nContext.Provider>,
  );
  return within(screen.getByRole("group", { name: "Window" })).getAllByRole("button");
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("WindowControls", () => {
  it("orders Minimize, Maximize and Close, out of the tab order", () => {
    const buttons = renderControls();
    expect(buttons.map((button) => button.getAttribute("aria-label"))).toEqual(["Minimize", "Maximize", "Close"]);
    expect(buttons.map((button) => button.tabIndex)).toEqual([-1, -1, -1]);
    expect(buttons.map((button) => button.getAttribute("type"))).toEqual(["button", "button", "button"]);
  });

  it("swaps the middle glyph and name when the window is maximized", () => {
    expect(renderControls()[1].querySelector(".icon--window-maximize")).not.toBeNull();
    cleanup();
    const restore = renderControls(true)[1];
    expect(restore.getAttribute("aria-label")).toBe("Restore");
    expect(restore.querySelector(".icon--window-restore")).not.toBeNull();
    expect(restore.querySelector(".icon--window-maximize")).toBeNull();
  });

  it("drives the window", () => {
    const [minimize, maximize, close] = renderControls();
    fireEvent.click(minimize);
    expect(appWindow.minimize).toHaveBeenCalledOnce();
    fireEvent.click(maximize);
    expect(appWindow.toggleMaximize).toHaveBeenCalledOnce();
    fireEvent.click(close);
    expect(appWindow.close).toHaveBeenCalledOnce();
  });

  it("names a button in a tooltip on hover", () => {
    vi.useFakeTimers();
    try {
      fireEvent.mouseEnter(renderControls()[2]);
      act(() => {
        vi.advanceTimersByTime(250);
      });
      expect(document.querySelector(".tooltip")?.textContent).toBe("Close");
    } finally {
      vi.useRealTimers();
    }
  });

  it("survives a window call that is refused", () => {
    appWindow.close.mockReturnValueOnce(Promise.reject(new Error("refused")));
    expect(() => fireEvent.click(renderControls()[2])).not.toThrow();
  });
});
