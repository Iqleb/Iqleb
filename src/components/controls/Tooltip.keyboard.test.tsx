import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Tooltip } from "./Tooltip";

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  document.documentElement.removeAttribute("dir");
});

const tip = () => document.body.querySelector<HTMLElement>(".tooltip");
const wait = (ms = 0) =>
  act(() => {
    vi.advanceTimersByTime(ms);
  });

function renderTip(disabled = false) {
  const view = render(
    <Tooltip label="Settings" disabled={disabled}>
      <button type="button">gear</button>
    </Tooltip>,
  );
  return { view, button: screen.getByRole("button", { name: "gear" }) };
}

function keyboardModality(visible: boolean) {
  const matches = Element.prototype.matches;
  vi.spyOn(Element.prototype, "matches").mockImplementation(function (this: Element, selector: string) {
    return selector === ":focus-visible" ? visible : matches.call(this, selector);
  });
}

describe("Tooltip with the keyboard", () => {
  it("opens at once on keyboard focus and closes when focus leaves", () => {
    keyboardModality(true);
    const { button } = renderTip();
    fireEvent.focus(button);
    wait();
    expect(tip()?.textContent).toBe("Settings");
    fireEvent.blur(button);
    wait();
    expect(tip()).toBeNull();
  });

  it("stays shut when a pointer gave the focus", () => {
    keyboardModality(false);
    const { button } = renderTip();
    fireEvent.focus(button);
    wait(1000);
    expect(tip()).toBeNull();
  });

  it("stays shut when a press gave the focus to a list that the engine rings all the same, and opens on the next key", () => {
    keyboardModality(true);
    const { button } = renderTip();
    fireEvent.mouseDown(button);
    fireEvent.focus(button);
    wait(1000);
    expect(tip()).toBeNull();
    fireEvent.blur(button);
    fireEvent.keyDown(document.body, { key: "Tab" });
    fireEvent.focus(button);
    wait();
    expect(tip()?.textContent).toBe("Settings");
  });

  it("stays shut on keyboard focus while disabled", () => {
    keyboardModality(true);
    const { button } = renderTip(true);
    fireEvent.focus(button);
    wait(1000);
    expect(tip()).toBeNull();
  });

  it("closes when its control becomes disabled while open", () => {
    keyboardModality(true);
    const { view, button } = renderTip();
    fireEvent.focus(button);
    wait();
    view.rerender(
      <Tooltip label="Settings" disabled>
        <button type="button">gear</button>
      </Tooltip>,
    );
    expect(tip()).toBeNull();
  });

  it("leaves no bubble or timer behind when it unmounts", () => {
    keyboardModality(true);
    const { view, button } = renderTip();
    fireEvent.mouseEnter(button);
    view.unmount();
    expect(vi.getTimerCount()).toBe(0);
    expect(tip()).toBeNull();
  });
});

describe("Tooltip placement", () => {
  function place(anchor: { left: number; top: number }, dir: "ltr" | "rtl") {
    document.documentElement.dir = dir;
    vi.spyOn(document.documentElement, "clientWidth", "get").mockReturnValue(400);
    vi.spyOn(document.documentElement, "clientHeight", "get").mockReturnValue(300);
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      return this.classList.contains("tooltip")
        ? new DOMRect(0, 0, 100, 24)
        : new DOMRect(anchor.left, anchor.top, 32, 32);
    });
    fireEvent.mouseEnter(renderTip().button);
    wait(250);
    return { left: tip()!.style.left, top: tip()!.style.top, visibility: tip()!.style.visibility };
  }

  it.each(["ltr", "rtl"] as const)("centres under the control in a %s window", (dir) => {
    expect(place({ left: 184, top: 40 }, dir)).toEqual({ left: "150px", top: "78px", visibility: "" });
  });

  it.each(["ltr", "rtl"] as const)("stays inside both side edges in a %s window", (dir) => {
    expect(place({ left: 0, top: 40 }, dir).left).toBe("8px");
    cleanup();
    expect(place({ left: 368, top: 40 }, dir).left).toBe("292px");
  });

  it("opens above a control in the lower half of the window, clear of the row under it", () => {
    expect(place({ left: 184, top: 140 }, "ltr").top).toBe("178px");
    cleanup();
    expect(place({ left: 184, top: 160 }, "ltr").top).toBe("130px");
  });

  it("turns above the control when there is no room below", () => {
    expect(place({ left: 184, top: 260 }, "ltr").top).toBe("230px");
  });
});
