import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { ISLANDS, type IslandSide } from "../../hooks/useIslandWidths";
import { makeTranslator, type Lang } from "../../i18n";
import { WidthHandle } from "./WidthHandle";

const onWidth = vi.fn();

function Island({ side, max, lang }: { side: IslandSide; max: number; lang: Lang }) {
  const [width, setWidth] = useState<number>(ISLANDS[side].default);
  return (
    <I18nContext.Provider value={makeTranslator(lang)}>
      <WidthHandle
        side={side}
        width={width}
        max={max}
        onWidth={(next, keep) => {
          onWidth(next, keep);
          setWidth(next);
        }}
      />
    </I18nContext.Provider>
  );
}

function handle(side: IslandSide, dir: "ltr" | "rtl" = "ltr", max: number = ISLANDS[side].max) {
  document.documentElement.dir = dir;
  render(<Island side={side} max={max} lang={dir === "rtl" ? "ar" : "en"} />);
  return screen.getByRole("separator");
}

const now = (separator: HTMLElement) => Number(separator.getAttribute("aria-valuenow"));
const pointer = (type: string, separator: HTMLElement, clientX: number) =>
  fireEvent(separator, new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX }));

beforeEach(() => {
  Element.prototype.setPointerCapture = vi.fn();
});

afterEach(() => {
  cleanup();
  onWidth.mockReset();
  document.documentElement.dir = "ltr";
  document.documentElement.removeAttribute("data-resizing");
});

describe("the width handle as a separator", () => {
  it("is a focusable vertical separator that says its limits and its width in CSS px", () => {
    const list = handle("list");
    expect(list.tagName).toBe("DIV");
    expect(list.getAttribute("aria-orientation")).toBe("vertical");
    expect(list.tabIndex).toBe(0);
    expect(list.getAttribute("aria-valuemin")).toBe("160");
    expect(list.getAttribute("aria-valuemax")).toBe("440");
    expect(list.getAttribute("aria-valuenow")).toBe("240");
    expect(list.getAttribute("aria-label")).toBe("Width of the Conversions list");
    cleanup();
    const panel = handle("panel");
    expect(panel.getAttribute("aria-valuemin")).toBe("280");
    expect(panel.getAttribute("aria-valuemax")).toBe("600");
    expect(panel.getAttribute("aria-valuenow")).toBe("380");
    expect(panel.getAttribute("aria-label")).toBe("Width of the panel");
  });

  it("says the widest the window allows as its maximum", () => {
    expect(handle("list", "ltr", 388).getAttribute("aria-valuemax")).toBe("388");
  });

  it("is named in Arabic without a side of the screen", () => {
    expect(handle("list", "rtl").getAttribute("aria-label")).toBe("عرض قائمة التحويلات");
    cleanup();
    expect(handle("panel", "rtl").getAttribute("aria-label")).toBe("عرض اللوحة");
  });
});

describe("the width handle under the keyboard", () => {
  it("moves the list edge the way the arrow points, 16px a step", () => {
    const ltr = handle("list");
    fireEvent.keyDown(ltr, { key: "ArrowRight" });
    expect(now(ltr)).toBe(256);
    fireEvent.keyDown(ltr, { key: "ArrowLeft" });
    fireEvent.keyDown(ltr, { key: "ArrowLeft" });
    expect(now(ltr)).toBe(224);
    cleanup();
    const rtl = handle("list", "rtl");
    fireEvent.keyDown(rtl, { key: "ArrowRight" });
    expect(now(rtl)).toBe(224);
    fireEvent.keyDown(rtl, { key: "ArrowLeft" });
    fireEvent.keyDown(rtl, { key: "ArrowLeft" });
    expect(now(rtl)).toBe(256);
  });

  it("moves the panel edge the way the arrow points", () => {
    const ltr = handle("panel");
    fireEvent.keyDown(ltr, { key: "ArrowRight" });
    expect(now(ltr)).toBe(364);
    cleanup();
    const rtl = handle("panel", "rtl");
    fireEvent.keyDown(rtl, { key: "ArrowRight" });
    expect(now(rtl)).toBe(396);
  });

  it("moves 48px with Shift", () => {
    const list = handle("list");
    fireEvent.keyDown(list, { key: "ArrowRight", shiftKey: true });
    expect(now(list)).toBe(288);
    fireEvent.keyDown(list, { key: "ArrowLeft", shiftKey: true });
    fireEvent.keyDown(list, { key: "ArrowLeft", shiftKey: true });
    expect(now(list)).toBe(192);
  });

  it.each([
    ["list", 160, 440, 240],
    ["panel", 280, 600, 380],
  ] as const)("gives the %s its minimum on Home, its maximum on End and its default on Enter", (side, min, max, fallback) => {
    const separator = handle(side);
    fireEvent.keyDown(separator, { key: "Home" });
    expect(now(separator)).toBe(min);
    fireEvent.keyDown(separator, { key: "End" });
    expect(now(separator)).toBe(max);
    fireEvent.keyDown(separator, { key: "Enter" });
    expect(now(separator)).toBe(fallback);
    expect(onWidth.mock.calls).toEqual([
      [min, true],
      [max, true],
      [fallback, true],
    ]);
  });

  it("stops at its limits", () => {
    const list = handle("list", "ltr", 260);
    fireEvent.keyDown(list, { key: "ArrowRight", shiftKey: true });
    expect(now(list)).toBe(260);
    fireEvent.keyDown(list, { key: "End" });
    expect(now(list)).toBe(260);
    fireEvent.keyDown(list, { key: "Home" });
    fireEvent.keyDown(list, { key: "ArrowLeft" });
    expect(now(list)).toBe(160);
  });

  it("keeps its keys from the window and leaves every other key alone", () => {
    const seen = vi.fn();
    window.addEventListener("keydown", seen);
    const list = handle("list");
    for (const key of ["ArrowRight", "ArrowLeft", "Home", "End", "Enter"]) fireEvent.keyDown(list, { key });
    expect(seen).not.toHaveBeenCalled();
    fireEvent.keyDown(list, { key: "F6" });
    fireEvent.keyDown(list, { key: "ArrowRight", ctrlKey: true });
    expect(seen).toHaveBeenCalledTimes(2);
    expect(seen.mock.calls.every(([event]) => !event.defaultPrevented)).toBe(true);
    window.removeEventListener("keydown", seen);
  });
});

describe("the width handle under the pointer", () => {
  it("widens the list by a drag of +50px in LTR and narrows it in RTL", () => {
    const ltr = handle("list");
    pointer("pointerdown", ltr, 300);
    pointer("pointermove", ltr, 350);
    expect(now(ltr)).toBe(290);
    pointer("pointerup", ltr, 350);
    expect(now(ltr)).toBe(290);
    cleanup();
    const rtl = handle("list", "rtl");
    pointer("pointerdown", rtl, 300);
    pointer("pointermove", rtl, 350);
    pointer("pointerup", rtl, 350);
    expect(now(rtl)).toBe(190);
  });

  it("narrows the panel by a drag of +50px in LTR and widens it in RTL", () => {
    const ltr = handle("panel");
    pointer("pointerdown", ltr, 600);
    pointer("pointermove", ltr, 650);
    pointer("pointerup", ltr, 650);
    expect(now(ltr)).toBe(330);
    cleanup();
    const rtl = handle("panel", "rtl");
    pointer("pointerdown", rtl, 600);
    pointer("pointermove", rtl, 650);
    pointer("pointerup", rtl, 650);
    expect(now(rtl)).toBe(430);
  });

  it("keeps the width only when the pointer is let go", () => {
    const list = handle("list");
    pointer("pointerdown", list, 300);
    pointer("pointermove", list, 310);
    pointer("pointermove", list, 350);
    expect(onWidth.mock.calls).toEqual([
      [250, false],
      [290, false],
    ]);
    pointer("pointerup", list, 350);
    expect(onWidth.mock.calls.at(-1)).toEqual([290, true]);
    pointer("pointermove", list, 400);
    expect(onWidth).toHaveBeenCalledTimes(3);
  });

  it("captures the pointer, shows the bar and turns text selection off while dragging", () => {
    const list = handle("list");
    pointer("pointerdown", list, 300);
    expect(Element.prototype.setPointerCapture).toHaveBeenCalledOnce();
    expect(list.hasAttribute("data-dragging")).toBe(true);
    expect(document.documentElement.hasAttribute("data-resizing")).toBe(true);
    pointer("pointercancel", list, 300);
    expect(list.hasAttribute("data-dragging")).toBe(false);
    expect(document.documentElement.hasAttribute("data-resizing")).toBe(false);
  });

  it("keeps nothing for a press that did not move", () => {
    const list = handle("list");
    pointer("pointerdown", list, 300);
    pointer("pointerup", list, 300);
    expect(onWidth).not.toHaveBeenCalled();
  });

  it("ignores a press of any button but the main one", () => {
    const list = handle("list");
    fireEvent(list, new MouseEvent("pointerdown", { bubbles: true, cancelable: true, button: 2, clientX: 300 }));
    pointer("pointermove", list, 350);
    pointer("pointerup", list, 350);
    expect(Element.prototype.setPointerCapture).not.toHaveBeenCalled();
    expect(list.hasAttribute("data-dragging")).toBe(false);
    expect(document.documentElement.hasAttribute("data-resizing")).toBe(false);
    expect(onWidth).not.toHaveBeenCalled();
  });

  it("turns text selection back on when the handle leaves mid-drag", () => {
    const list = handle("list");
    pointer("pointerdown", list, 300);
    cleanup();
    expect(document.documentElement.hasAttribute("data-resizing")).toBe(false);
  });

  it("goes back to the default on a double-click", () => {
    const list = handle("list");
    fireEvent.keyDown(list, { key: "End" });
    fireEvent.doubleClick(list);
    expect(now(list)).toBe(240);
    expect(onWidth.mock.calls.at(-1)).toEqual([240, true]);
    cleanup();
    const panel = handle("panel");
    fireEvent.keyDown(panel, { key: "Home" });
    fireEvent.doubleClick(panel);
    expect(now(panel)).toBe(380);
  });
});
