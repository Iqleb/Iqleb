import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Menu } from "./Menu";

const sizes = new Set<() => void>();
let button = new DOMRect(700, 52, 100, 28);
let view = { width: 1024, height: 640 };

beforeEach(() => {
  button = new DOMRect(700, 52, 100, 28);
  view = { width: 1024, height: 640 };
  vi.stubGlobal(
    "ResizeObserver",
    class {
      follow: () => void;
      constructor(callback: () => void) {
        this.follow = callback;
      }
      observe() {
        sizes.add(this.follow);
      }
      disconnect() {
        sizes.delete(this.follow);
      }
    },
  );
  vi.spyOn(document.documentElement, "clientWidth", "get").mockImplementation(() => view.width);
  vi.spyOn(document.documentElement, "clientHeight", "get").mockImplementation(() => view.height);
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    if (this.matches("[aria-haspopup]")) return button;
    if (!this.matches(".menu__pop")) return new DOMRect();
    return new DOMRect(30 + (parseFloat(this.style.left) || 0), 40 + (parseFloat(this.style.top) || 0), 260, 200);
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.documentElement.removeAttribute("dir");
});

function open() {
  render(
    <main>
      <Menu className="small" items={[{ id: "first", label: "First", run: () => {} }]}>
        Open with
      </Menu>
    </main>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Open with" }));
}

const drawn = () => screen.getByRole("menu").closest(".menu__pop")!.getBoundingClientRect();

describe("where a menu of the stage header is drawn", () => {
  it("hangs 4px under its button with its end edge on the button's, in both directions", () => {
    open();
    expect(drawn()).toMatchObject({ right: 800, top: 84 });
    cleanup();
    document.documentElement.dir = "rtl";
    open();
    expect(drawn()).toMatchObject({ left: 700, top: 84 });
  });

  it("moves up until it ends 4px inside a window that is too short for it", () => {
    view.height = 250;
    open();
    expect(drawn().bottom).toBe(246);
  });

  it("stays 4px inside the window at its start side", () => {
    button = new DOMRect(20, 52, 100, 28);
    open();
    expect(drawn().left).toBe(4);
  });

  it("stays with its button while the stage changes size or scrolls", () => {
    open();
    button = new DOMRect(400, 52, 100, 28);
    act(() => sizes.forEach((follow) => follow()));
    expect(drawn()).toMatchObject({ right: 500, top: 84 });
    button = new DOMRect(400, 12, 100, 28);
    fireEvent.scroll(screen.getByRole("main"));
    expect(drawn()).toMatchObject({ right: 500, top: 44 });
    fireEvent.click(screen.getByRole("button", { name: "Open with" }));
    expect(sizes.size).toBe(0);
  });
});
