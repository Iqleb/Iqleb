import { cleanup, fireEvent, render } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { KEYMAP } from "../keymap";
import { useBinding, useKeymap } from "./useKeymap";

const onCancel = vi.fn();
const onClose = vi.fn();

function Harness({ panel = true, children }: { panel?: boolean; children?: ReactNode }) {
  useKeymap(KEYMAP, {});
  const cancel = useBinding("cancel");
  const close = useBinding("closePanel");
  return (
    <>
      <button type="button" onClick={onCancel} {...cancel}>
        Cancel
      </button>
      {panel && (
        <aside data-dismissable="" data-panel="">
          <input aria-label="name" />
          <button type="button" onClick={onClose} {...close}>
            Close
          </button>
          {children}
        </aside>
      )}
    </>
  );
}

const escape = (target: Element | Window = window, init: KeyboardEventInit = {}) => {
  const event = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, key: "Escape", code: "Escape", ...init });
  fireEvent(target, event);
  return event.defaultPrevented;
};

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("useKeymap with an end panel open", () => {
  it("closes the panel on Escape and leaves the work behind it running", () => {
    render(<Harness />);
    expect(escape()).toBe(true);
    expect(onClose).toHaveBeenCalledOnce();
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("cancels work again once the panel is gone", () => {
    render(<Harness panel={false} />);
    expect(escape()).toBe(true);
    expect(onCancel).toHaveBeenCalledOnce();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("closes the panel from a text field inside it", () => {
    const { getByLabelText } = render(<Harness />);
    expect(escape(getByLabelText("name"))).toBe(true);
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("gives Escape to a layer above the panel first, one layer for each press", () => {
    for (const layer of [<div role="menu" />, <div role="listbox" />, <div data-dismissable="" />]) {
      render(<Harness>{layer}</Harness>);
      expect(escape()).toBe(false);
      expect(onClose).not.toHaveBeenCalled();
      expect(onCancel).not.toHaveBeenCalled();
      cleanup();
    }
  });

  it("closes the panel before a layer that it lies over", () => {
    for (const layer of [<div role="menu" />, <div role="listbox" />, <div data-dismissable="" />]) {
      render(
        <>
          <main inert>{layer}</main>
          <Harness />
        </>,
      );
      expect(escape()).toBe(true);
      expect(onClose).toHaveBeenCalledOnce();
      expect(onCancel).not.toHaveBeenCalled();
      cleanup();
      vi.clearAllMocks();
    }
  });

  it("leaves the panel open while a dialog is open", () => {
    render(
      <Harness>
        <dialog open aria-label="About" />
      </Harness>,
    );
    escape();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("claims a held Escape without closing twice", () => {
    render(<Harness />);
    escape();
    expect(escape(window, { repeat: true })).toBe(true);
    expect(onClose).toHaveBeenCalledOnce();
  });
});
