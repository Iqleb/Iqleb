import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LIGHT_OUT_MS } from "../../motion";
import { FirstLight } from "./FirstLight";

const light = () => document.querySelector(".light");

function setHidden(hidden: boolean) {
  Object.defineProperty(document, "hidden", { configurable: true, value: hidden });
  document.dispatchEvent(new Event("visibilitychange"));
}

beforeEach(() => vi.useFakeTimers());

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  Object.defineProperty(document, "hidden", { configurable: true, value: false });
});

describe("FirstLight", () => {
  it("waits for the settings, then shows and records that it was seen once", () => {
    const onSeen = vi.fn();
    const view = render(<FirstLight loaded={false} seen={false} idle dragging={false} onSeen={onSeen} />);
    expect(light()).toBeNull();
    view.rerender(<FirstLight loaded seen={false} idle dragging={false} onSeen={onSeen} />);
    expect(light()?.getAttribute("aria-hidden")).toBe("true");
    expect(onSeen).toHaveBeenCalledOnce();
    view.rerender(<FirstLight loaded seen idle dragging={false} onSeen={onSeen} />);
    expect(light()).not.toBeNull();
    expect(onSeen).toHaveBeenCalledOnce();
  });

  it("shows on later idle starts even after it has been seen without recording again", () => {
    const onSeen = vi.fn();
    render(<FirstLight loaded seen idle dragging={false} onSeen={onSeen} />);
    expect(light()?.getAttribute("aria-hidden")).toBe("true");
    expect(onSeen).not.toHaveBeenCalled();
  });

  it("does not show when a file is already open, then appears when returning to idle", () => {
    const onSeen = vi.fn();
    const view = render(<FirstLight loaded seen={false} idle={false} dragging={false} onSeen={onSeen} />);
    expect(light()).toBeNull();
    expect(onSeen).not.toHaveBeenCalled();
    view.rerender(<FirstLight loaded seen={false} idle dragging={false} onSeen={onSeen} />);
    expect(light()).not.toBeNull();
    expect(onSeen).toHaveBeenCalledOnce();
  });

  it("fades out when a file opens and returns when going back to idle", () => {
    const view = render(<FirstLight loaded seen idle dragging={false} onSeen={() => {}} />);
    expect(light()).not.toBeNull();
    view.rerender(<FirstLight loaded seen idle={false} dragging={false} onSeen={() => {}} />);
    expect(light()?.hasAttribute("data-leaving")).toBe(true);
    act(() => void vi.advanceTimersByTime(LIGHT_OUT_MS - 1));
    expect(light()).not.toBeNull();
    act(() => void vi.advanceTimersByTime(1));
    expect(light()).toBeNull();
    view.rerender(<FirstLight loaded seen idle dragging={false} onSeen={() => {}} />);
    expect(light()).not.toBeNull();
    expect(light()?.hasAttribute("data-leaving")).toBe(false);
  });

  it("cancels leaving and stays visible when returning to idle before the fade ends", () => {
    const view = render(<FirstLight loaded seen idle dragging={false} onSeen={() => {}} />);
    view.rerender(<FirstLight loaded seen idle={false} dragging={false} onSeen={() => {}} />);
    expect(light()?.hasAttribute("data-leaving")).toBe(true);
    act(() => void vi.advanceTimersByTime(LIGHT_OUT_MS - 1));
    view.rerender(<FirstLight loaded seen idle dragging={false} onSeen={() => {}} />);
    act(() => void vi.advanceTimersByTime(LIGHT_OUT_MS));
    expect(light()).not.toBeNull();
    expect(light()?.hasAttribute("data-leaving")).toBe(false);
  });

  it("hides while the window is hidden and returns when visible again on idle", () => {
    render(<FirstLight loaded seen idle dragging={false} onSeen={() => {}} />);
    expect(light()).not.toBeNull();
    act(() => setHidden(true));
    expect(light()).toBeNull();
    act(() => setHidden(false));
    expect(light()).not.toBeNull();
  });

  it("waits when initially mounted hidden and shows once visible on idle", () => {
    const onSeen = vi.fn();
    Object.defineProperty(document, "hidden", { configurable: true, value: true });
    render(<FirstLight loaded seen={false} idle dragging={false} onSeen={onSeen} />);
    expect(light()).toBeNull();
    expect(onSeen).not.toHaveBeenCalled();
    act(() => setHidden(false));
    expect(light()).not.toBeNull();
    expect(onSeen).toHaveBeenCalledOnce();
  });

  it("marks the light while a file is dragged over it", () => {
    render(<FirstLight loaded seen={false} idle dragging onSeen={() => {}} />);
    expect(light()?.hasAttribute("data-dragging")).toBe(true);
  });
});
