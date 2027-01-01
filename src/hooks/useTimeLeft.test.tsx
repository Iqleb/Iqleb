import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useTimeLeft } from "./useTimeLeft";

type Props = { id: string; percent: number | null; key: string };

const render = (percent: number | null) =>
  renderHook((props: Props) => useTimeLeft(props.id, props.percent, props.key), {
    initialProps: { id: "one", percent, key: "write" },
  });

const wait = (ms: number) => act(() => vi.advanceTimersByTime(ms));

function running() {
  const view = render(10);
  wait(4000);
  view.rerender({ id: "one", percent: 50, key: "write" });
  return view;
}

beforeEach(() => vi.useFakeTimers());

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("useTimeLeft", () => {
  it.each([null, 0, 10])("starts with no estimate and a bar of %s", (percent) => {
    expect(render(percent).result.current).toEqual({ left: null, bar: percent });
  });

  it("estimates the seconds left once there is progress to measure", () => {
    expect(running().result.current).toEqual({ left: 5, bar: 50 });
  });

  it("counts down on each tick without new progress", () => {
    const view = running();
    wait(1000);
    expect(view.result.current.left).toBeGreaterThan(0);
  });

  it("says finishing at the end", () => {
    const view = running();
    view.rerender({ id: "one", percent: 99.6, key: "write" });
    expect(view.result.current.left).toBe("finishing");
  });

  it("never moves the bar back, and drops the estimate on a fall", () => {
    const view = running();
    view.rerender({ id: "one", percent: 30, key: "write" });
    expect(view.result.current).toEqual({ left: null, bar: 50 });
  });

  it("measures a new step afresh", () => {
    const view = running();
    view.rerender({ id: "one", percent: 60, key: "verify" });
    expect(view.result.current).toEqual({ left: null, bar: 60 });
  });

  it("forgets the bar and the estimate for another operation", () => {
    const view = running();
    view.rerender({ id: "two", percent: 5, key: "write" });
    expect(view.result.current).toEqual({ left: null, bar: 5 });
  });

  it("empties while the progress is unknown", () => {
    const view = running();
    view.rerender({ id: "one", percent: null, key: "write" });
    expect(view.result.current).toEqual({ left: null, bar: null });
  });

  it("stops its clock on unmount", () => {
    const view = running();
    expect(vi.getTimerCount()).toBe(1);
    view.unmount();
    expect(vi.getTimerCount()).toBe(0);
  });
});
