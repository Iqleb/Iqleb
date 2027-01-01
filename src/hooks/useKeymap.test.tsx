import { act, cleanup, fireEvent, render } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Tooltip } from "../components/controls/Tooltip";
import { KEYMAP, resolveKeymap, type ActionId, type Keymap } from "../keymap";
import { useBinding, useKeymap } from "./useKeymap";

const onOpen = vi.fn();
const onConvert = vi.fn();
const onCancel = vi.fn();

function Harness({
  keymap = KEYMAP,
  handlers = { open: onOpen },
  disabled = false,
  children,
}: {
  keymap?: Keymap;
  handlers?: Partial<Record<ActionId, () => void>>;
  disabled?: boolean;
  children?: ReactNode;
}) {
  useKeymap(keymap, handlers);
  const convert = useBinding("convert");
  const cancel = useBinding("cancel");
  return (
    <>
      <input aria-label="delimiter" />
      <button type="button" disabled={disabled} onClick={onConvert} {...convert}>
        Convert
      </button>
      <button type="button" onClick={onCancel} {...cancel}>
        Cancel
      </button>
      {children}
    </>
  );
}

const press = (init: KeyboardEventInit, target: Element | Window = window) => {
  const event = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
  fireEvent(target, event);
  return event.defaultPrevented;
};
const ctrlO = { key: "o", code: "KeyO", ctrlKey: true };
const ctrlEnter = { key: "Enter", code: "Enter", ctrlKey: true };
const escape = { key: "Escape", code: "Escape" };

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("useKeymap", () => {
  it("runs a handler and claims the key", () => {
    render(<Harness />);
    expect(press(ctrlO)).toBe(true);
    expect(onOpen).toHaveBeenCalledOnce();
  });

  it("clicks the control bound to an action that has no handler", () => {
    render(<Harness />);
    expect(press(ctrlEnter)).toBe(true);
    expect(onConvert).toHaveBeenCalledOnce();
  });

  it("leaves the key alone when the bound control is disabled", () => {
    render(<Harness disabled />);
    expect(press(ctrlEnter)).toBe(false);
    expect(onConvert).not.toHaveBeenCalled();
  });

  it("leaves the key alone when nothing is bound", () => {
    render(<Harness handlers={{}} />);
    expect(press(ctrlO)).toBe(false);
    expect(press({ key: "F1", code: "F1" })).toBe(false);
  });

  it("claims a held key without running the action again", () => {
    render(<Harness />);
    press(ctrlO);
    expect(press({ ...ctrlO, repeat: true })).toBe(true);
    expect(onOpen).toHaveBeenCalledOnce();
  });

  it("does nothing while text is being composed or the key is already handled", () => {
    render(<Harness />);
    expect(press({ ...ctrlO, isComposing: true })).toBe(false);
    const handled = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...ctrlO });
    handled.preventDefault();
    fireEvent(window, handled);
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("does nothing while a dialog is open", () => {
    render(
      <Harness>
        <dialog open aria-label="Help" />
      </Harness>,
    );
    press(ctrlO);
    press(ctrlEnter);
    press(escape);
    expect(onOpen).not.toHaveBeenCalled();
    expect(onConvert).not.toHaveBeenCalled();
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("fires modified chords from a text field but keeps Enter and Escape for the field", () => {
    const { getByLabelText } = render(<Harness />);
    const field = getByLabelText("delimiter");
    expect(press(ctrlO, field)).toBe(true);
    expect(onOpen).toHaveBeenCalledOnce();
    expect(press(ctrlEnter, field)).toBe(false);
    expect(press(escape, field)).toBe(false);
    expect(onConvert).not.toHaveBeenCalled();
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("gives Escape to an open menu, list or popover before it cancels work", () => {
    for (const layer of [<div role="menu" />, <div role="listbox" />, <div data-dismissable="" />]) {
      render(<Harness>{layer}</Harness>);
      expect(press(escape)).toBe(false);
      expect(onCancel).not.toHaveBeenCalled();
      cleanup();
    }
    render(<Harness />);
    expect(press(escape)).toBe(true);
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("gives Escape to a layer that closes itself before the key reaches the window", () => {
    const { getByTestId } = render(
      <Harness>
        <div data-dismissable="" data-testid="layer" />
      </Harness>,
    );
    const layer = getByTestId("layer");
    const close = () => layer.removeAttribute("data-dismissable");
    document.addEventListener("keydown", close);
    try {
      expect(press(escape, document.body)).toBe(false);
      expect(layer.hasAttribute("data-dismissable")).toBe(false);
      expect(onCancel).not.toHaveBeenCalled();
      expect(press(escape, document.body)).toBe(true);
      expect(onCancel).toHaveBeenCalledOnce();
    } finally {
      document.removeEventListener("keydown", close);
    }
  });

  it("closes an open tooltip and cancels with one Escape", () => {
    vi.useFakeTimers();
    try {
      const { getByText } = render(
        <Harness>
          <Tooltip label="Help">
            <button type="button">hovered</button>
          </Tooltip>
        </Harness>,
      );
      fireEvent.mouseEnter(getByText("hovered"));
      act(() => {
        vi.advanceTimersByTime(250);
      });
      expect(document.querySelector(".tooltip")).not.toBeNull();
      expect(press(escape, document.body)).toBe(true);
      expect(document.querySelector(".tooltip")).toBeNull();
      expect(onCancel).toHaveBeenCalledOnce();
    } finally {
      vi.useRealTimers();
    }
  });

  it("follows overrides from settings, including an action turned off", () => {
    render(<Harness keymap={resolveKeymap({ open: "Control+Shift+O", convert: null })} />);
    expect(press(ctrlO)).toBe(false);
    expect(press({ key: "O", code: "KeyO", ctrlKey: true, shiftKey: true })).toBe(true);
    expect(onOpen).toHaveBeenCalledOnce();
    expect(press(ctrlEnter)).toBe(false);
  });

  it("swallows browser accelerators even when no action uses them", () => {
    render(<Harness />);
    expect(press({ key: "F5", code: "F5" })).toBe(true);
    expect(press({ key: "r", code: "KeyR", ctrlKey: true })).toBe(true);
    expect(press({ key: "c", code: "KeyC", ctrlKey: true })).toBe(false);
  });

  it("blocks the default context menu outside text fields", () => {
    const { getByLabelText, getByText } = render(<Harness />);
    const menu = (target: Element) => {
      const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
      fireEvent(target, event);
      return event.defaultPrevented;
    };
    expect(menu(getByText("Convert"))).toBe(true);
    expect(menu(getByLabelText("delimiter"))).toBe(false);
  });

  it("blocks Ctrl+wheel zoom and leaves plain scrolling alone", () => {
    render(<Harness />);
    const wheel = (init: WheelEventInit) => {
      const event = new WheelEvent("wheel", { bubbles: true, cancelable: true, ...init });
      fireEvent(window, event);
      return event.defaultPrevented;
    };
    expect(wheel({ ctrlKey: true })).toBe(true);
    expect(wheel({})).toBe(false);
  });

  it("stops listening when it unmounts", () => {
    const { unmount } = render(<Harness />);
    unmount();
    expect(press(ctrlO)).toBe(false);
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("leaves Alt+Down on a select to the select", () => {
    const next = vi.fn();
    const { container } = render(
      <Harness handlers={{ nextConversion: next }}>
        <select aria-label="target" />
      </Harness>,
    );
    const altDown = { key: "ArrowDown", code: "ArrowDown", altKey: true };
    expect(press(altDown, container.querySelector("select")!)).toBe(false);
    expect(next).not.toHaveBeenCalled();
    expect(press(altDown)).toBe(true);
    expect(next).toHaveBeenCalledOnce();
  });
});
