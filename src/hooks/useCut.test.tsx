import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useCut } from "./useCut";

let width = 100;
let watched: [Element, () => void][] = [];

beforeEach(() => {
  width = 100;
  watched = [];
  vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(100);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(() => width);
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(private changed: () => void) {}
      observe(element: Element) {
        watched.push([element, this.changed]);
      }
      disconnect() {
        watched = watched.filter(([, changed]) => changed !== this.changed);
      }
    },
  );
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function Box() {
  const [box, cut] = useCut<HTMLParagraphElement>();
  return <p ref={box}>{cut ? "cut" : "whole"}</p>;
}

it("says whether its box cuts the text, and measures again when the box changes size", () => {
  const { container, unmount } = render(<Box />);
  const box = container.querySelector("p")!;
  const resize = (next: number) => {
    width = next;
    act(() => watched.forEach(([, changed]) => changed()));
  };
  expect(box.textContent).toBe("whole");
  expect(watched.map(([element]) => element)).toEqual([box]);
  resize(60);
  expect(box.textContent).toBe("cut");
  resize(100);
  expect(box.textContent).toBe("whole");
  unmount();
  expect(watched).toEqual([]);
});
