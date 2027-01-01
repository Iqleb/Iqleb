import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useLayoutEffect } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Tooltip } from "./Tooltip";

beforeEach(() => {
  vi.useFakeTimers();
  fireEvent.keyDown(document.body, { key: "Tab" });
  fireEvent.mouseMove(document.body, { clientX: 999, clientY: 999 });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

function renderTip(disabled = false) {
  render(
    <Tooltip label="Settings" disabled={disabled}>
      <button type="button">gear</button>
    </Tooltip>,
  );
  return screen.getByRole("button", { name: "gear" });
}

function renderBesideList() {
  render(
    <>
      <select aria-label="If it exists" />
      <Tooltip label="Settings">
        <button type="button">gear</button>
      </Tooltip>
    </>,
  );
  return { button: screen.getByRole("button"), list: screen.getByRole("combobox") };
}

const tip = () => document.body.querySelector(".tooltip");
const wait = (ms: number) =>
  act(() => {
    vi.advanceTimersByTime(ms);
  });
const lieAt = (top: number) => {
  tip()!.getBoundingClientRect = () => new DOMRect(0, top, 80, 24);
};

describe("Tooltip", () => {
  it("opens after a hover delay, hidden from assistive technology, without a printed key", () => {
    fireEvent.mouseEnter(renderTip());
    act(() => {
      vi.advanceTimersByTime(200);
    });
    expect(tip()).toBeNull();
    act(() => {
      vi.advanceTimersByTime(100);
    });
    expect(tip()?.getAttribute("aria-hidden")).toBe("true");
    expect(tip()?.textContent).toBe("Settings");
    expect(tip()?.hasAttribute("data-dismissable")).toBe(false);
    expect(tip()?.parentElement).toBe(document.body);
  });

  it.each([
    ["the page", () => fireEvent.mouseMove(document.body, { clientX: 40, clientY: 130 })],
    ["the desktop", () => fireEvent.mouseLeave(document.documentElement, { clientX: 40, clientY: -1 })],
    ["a window over this one", () => fireEvent.mouseLeave(document.documentElement, { clientX: 40, clientY: 110 })],
  ])("stays open while the pointer is on the bubble and closes when it goes on to %s", (_, goOn) => {
    const button = renderTip();
    fireEvent.mouseEnter(button);
    wait(250);
    lieAt(100);
    fireEvent.mouseLeave(button);
    fireEvent.mouseMove(document.body, { clientX: 40, clientY: 110 });
    wait(500);
    expect(tip()).not.toBeNull();
    goOn();
    wait(100);
    expect(tip()).toBeNull();
  });

  it("stays open while the pointer goes from the bubble back to its control", () => {
    const button = renderTip();
    fireEvent.mouseEnter(button);
    wait(250);
    lieAt(100);
    fireEvent.mouseMove(document.body, { clientX: 40, clientY: 110 });
    fireEvent.mouseMove(button, { clientX: 40, clientY: 90 });
    wait(500);
    expect(tip()).not.toBeNull();
  });

  it("opens nothing for a control that comes to a resting pointer, until the pointer moves", () => {
    fireEvent.mouseMove(document.body, { clientX: 5, clientY: 5 });
    const button = renderTip();
    fireEvent.mouseEnter(button, { clientX: 5, clientY: 5 });
    fireEvent.mouseMove(button, { clientX: 5, clientY: 5 });
    wait(1000);
    expect(tip()).toBeNull();
    fireEvent.mouseMove(button, { clientX: 6, clientY: 5 });
    wait(250);
    expect(tip()?.textContent).toBe("Settings");
    fireEvent.pointerDown(button);
    fireEvent.mouseMove(button, { clientX: 7, clientY: 5 });
    wait(1000);
    expect(tip()).toBeNull();
  });

  it("opens once the pointer moves on a control, also when the browser never said that it came onto it", () => {
    const button = renderTip();
    for (const at of [40, 60]) {
      fireEvent.mouseMove(button, { clientX: at, clientY: 90 });
      wait(250);
      expect(tip()).not.toBeNull();
      fireEvent.mouseLeave(button);
      wait(100);
      expect(tip()).toBeNull();
    }
  });

  it.each([
    ["straight from the list", (list: HTMLElement, button: HTMLElement, chosen: { clientX: number; clientY: number }) => {
      fireEvent.mouseOut(list, { ...chosen, relatedTarget: button });
    }],
    ["from the window of its entries", (list: HTMLElement, button: HTMLElement, chosen: { clientX: number; clientY: number }) => {
      fireEvent.mouseMove(list, { clientX: 12, clientY: 28 });
      fireEvent.mouseOut(list, { clientX: 12, clientY: 30, relatedTarget: null });
      fireEvent.mouseOver(button, { ...chosen, relatedTarget: null });
    }],
    ["the keyboard opened the list", (list: HTMLElement, button: HTMLElement, chosen: { clientX: number; clientY: number }) => {
      fireEvent.mouseDown(document.body, { clientX: 900, clientY: 900 });
      fireEvent.change(list);
      fireEvent.mouseOver(button, { ...chosen, relatedTarget: null });
    }],
    ["the press on the list ended an edit elsewhere", (list: HTMLElement, button: HTMLElement, chosen: { clientX: number; clientY: number }) => {
      fireEvent.change(document.body);
      fireEvent.mouseOut(list, { ...chosen, relatedTarget: button });
    }],
  ])("opens nothing for a control that lay under the chosen entry of a drop-down list, until the pointer moves (%s)", (_, close) => {
    const { button, list } = renderBesideList();
    const chosen = { clientX: 60, clientY: 90 };
    fireEvent.mouseMove(list, { clientX: 10, clientY: 10 });
    fireEvent.mouseDown(list, { clientX: 10, clientY: 10 });
    close(list, button, chosen);
    fireEvent.mouseMove(button, chosen);
    wait(1000);
    expect(tip()).toBeNull();
    fireEvent.mouseMove(button, { clientX: 61, clientY: 90 });
    wait(250);
    expect(tip()?.textContent).toBe("Settings");
  });

  it("opens for a control the pointer comes to once it has moved beside the drop-down list", () => {
    const { button, list } = renderBesideList();
    fireEvent.mouseDown(list, { clientX: 10, clientY: 10 });
    fireEvent.mouseMove(document.body, { clientX: 12, clientY: 40 });
    fireEvent.mouseOut(document.body, { clientX: 60, clientY: 90, relatedTarget: button });
    wait(250);
    expect(tip()?.textContent).toBe("Settings");
  });

  it("stays shut after a press on a control that came to a resting pointer", () => {
    fireEvent.mouseMove(document.body, { clientX: 5, clientY: 5 });
    const button = renderTip();
    fireEvent.mouseEnter(button, { clientX: 5, clientY: 5 });
    fireEvent.pointerDown(button);
    fireEvent.mouseMove(button, { clientX: 6, clientY: 5 });
    wait(1000);
    expect(tip()).toBeNull();
  });

  it.each([
    ["Escape", () => fireEvent.keyDown(document, { key: "Escape" })],
    ["a change of the window's size", () => fireEvent(window, new Event("resize"))],
    ["a press by keyboard", (button: HTMLElement) => fireEvent.click(button)],
  ])("stays shut after %s on a control that came to a resting pointer", (_, close) => {
    const button = renderTip();
    act(() => button.focus());
    wait(1);
    expect(tip()).not.toBeNull();
    close(button);
    wait(1);
    expect(tip()).toBeNull();
    fireEvent.mouseMove(button, { clientX: 40, clientY: 90 });
    wait(1000);
    expect(tip()).toBeNull();
  });

  it("stays open for the keyboard while the mouse moves elsewhere", () => {
    const button = renderTip();
    act(() => button.focus());
    wait(1);
    lieAt(100);
    fireEvent.mouseMove(document.body, { clientX: 200, clientY: 200 });
    fireEvent.mouseMove(document.body, { clientX: 210, clientY: 200 });
    wait(1000);
    expect(tip()).not.toBeNull();
  });

  it("no longer follows the pointer once its control is gone", () => {
    const Moves = () => {
      useLayoutEffect(() => {
        document.dispatchEvent(new MouseEvent("mousemove", { clientX: 40, clientY: 110 }));
      });
      return null;
    };
    const { rerender } = render(
      <Tooltip label="Stops the conversion">
        <button type="button">Cancel</button>
      </Tooltip>,
    );
    fireEvent.mouseEnter(screen.getByRole("button"));
    wait(250);
    expect(tip()).not.toBeNull();
    const failed = vi.fn((event: Event) => event.preventDefault());
    window.addEventListener("error", failed);
    rerender(<Moves />);
    window.removeEventListener("error", failed);
    expect(tip()).toBeNull();
    expect(failed).not.toHaveBeenCalled();
  });

  it("keeps the bubble of a control under another bubble shut until the pointer has left that one", () => {
    render(
      <>
        <Tooltip label="Dates stay in these">
          <button type="button">below</button>
        </Tooltip>
        <Tooltip label="Reads the file again">
          <button type="button">above</button>
        </Tooltip>
      </>,
    );
    const [below, above] = screen.getAllByRole("button");
    fireEvent.mouseEnter(below, { clientX: 40, clientY: 130 });
    wait(250);
    lieAt(100);
    fireEvent.mouseLeave(below);
    fireEvent.mouseEnter(above, { clientX: 40, clientY: 110 });
    fireEvent.mouseMove(above, { clientX: 40, clientY: 110 });
    fireEvent.mouseMove(above, { clientX: 41, clientY: 110 });
    wait(500);
    expect([...document.querySelectorAll(".tooltip")].map((bubble) => bubble.textContent)).toEqual(["Dates stay in these"]);
    fireEvent.mouseMove(above, { clientX: 41, clientY: 95 });
    wait(250);
    expect([...document.querySelectorAll(".tooltip")].map((bubble) => bubble.textContent)).toEqual(["Reads the file again"]);
  });

  it("closes on a press through its bubble, so it does not cover what that press changes", () => {
    const button = renderTip();
    fireEvent.mouseEnter(button);
    wait(250);
    lieAt(100);
    fireEvent.mouseLeave(button);
    fireEvent.mouseMove(document.body, { clientX: 40, clientY: 110 });
    fireEvent.pointerDown(document.body, { clientX: 40, clientY: 110 });
    expect(tip()).toBeNull();
  });

  it("closes on Escape and on a press", () => {
    const button = renderTip();
    fireEvent.mouseEnter(button);
    act(() => {
      vi.advanceTimersByTime(250);
    });
    fireEvent.keyDown(document, { key: "Escape" });
    expect(tip()).toBeNull();
    fireEvent.mouseEnter(button);
    act(() => {
      vi.advanceTimersByTime(250);
    });
    fireEvent.pointerDown(button);
    expect(tip()).toBeNull();
  });

  it("closes when the window changes size, because its control may have moved", () => {
    fireEvent.mouseEnter(renderTip());
    act(() => {
      vi.advanceTimersByTime(250);
    });
    expect(tip()).not.toBeNull();
    fireEvent(window, new Event("resize"));
    expect(tip()).toBeNull();
  });

  it("closes when another window comes to the front, so it does not hang over what that window drops here", () => {
    const button = renderTip();
    act(() => button.focus());
    wait(1);
    expect(tip()).not.toBeNull();
    fireEvent.blur(window);
    expect(tip()).toBeNull();
  });

  it("follows its control when something moves it, and closes once the control has scrolled out of view", () => {
    const at = (top: number) => ({ left: 10, right: 50, width: 40, top, bottom: top + 20, height: 20 }) as DOMRect;
    const row = (label: string) => (
      <Tooltip label="Settings">
        <button type="button">{label}</button>
      </Tooltip>
    );
    const { rerender } = render(row("gear"));
    const button = screen.getByRole("button");
    const top = () => document.querySelector<HTMLElement>(".tooltip")!.style.top;
    const hit = vi.fn((): Element => button);
    document.elementFromPoint = hit;
    button.getBoundingClientRect = () => at(100);
    fireEvent.mouseEnter(button);
    act(() => {
      vi.advanceTimersByTime(250);
    });
    expect(top()).toBe("94px");
    button.getBoundingClientRect = () => at(60);
    fireEvent.scroll(document.body);
    expect(top()).toBe("54px");
    button.getBoundingClientRect = () => at(200);
    rerender(row("new row above"));
    expect(top()).toBe("194px");
    hit.mockReturnValue(document.body);
    fireEvent.scroll(document.body);
    expect(tip()).toBeNull();
  });

  it("closes on a press by keyboard, which arrives as a click", () => {
    const button = renderTip();
    fireEvent.mouseEnter(button);
    act(() => {
      vi.advanceTimersByTime(250);
    });
    fireEvent.click(button);
    act(() => {
      vi.advanceTimersByTime(0);
    });
    expect(tip()).toBeNull();
  });

  it("opens at once on keyboard focus, and stays closed when focus is handed over quietly", () => {
    const button = renderTip();
    vi.spyOn(button, "matches").mockReturnValue(true);
    const focused = () => {
      act(() => button.focus());
      act(() => void vi.advanceTimersByTime(10));
      const shown = tip() !== null;
      act(() => button.blur());
      act(() => void vi.advanceTimersByTime(10));
      return shown;
    };
    expect(focused()).toBe(true);
    button.setAttribute("data-quiet-focus", "");
    expect(focused()).toBe(false);
  });

  it("never opens while disabled", () => {
    fireEvent.mouseMove(document.body, { clientX: 5, clientY: 5 });
    const button = renderTip(true);
    fireEvent.mouseEnter(button, { clientX: 5, clientY: 5 });
    fireEvent.mouseMove(button, { clientX: 6, clientY: 5 });
    wait(1000);
    expect(tip()).toBeNull();
    fireEvent.mouseLeave(button);
    fireEvent.mouseEnter(button, { clientX: 7, clientY: 5 });
    wait(1000);
    expect(tip()).toBeNull();
  });
});
