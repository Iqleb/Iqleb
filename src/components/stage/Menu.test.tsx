import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Menu, type MenuItem } from "./Menu";

afterEach(cleanup);

function show(over: Partial<Parameters<typeof Menu>[0]> = {}) {
  const runs = { first: vi.fn(), second: vi.fn(), third: vi.fn() };
  const items: MenuItem[] = [
    { id: "first", label: "First", run: runs.first },
    { id: "second", label: "Second", run: runs.second },
    { id: "third", label: "Third", title: "The third one", separated: true, run: runs.third },
  ];
  render(
    <div>
      <button type="button">Before</button>
      <Menu className="iconbtn" label="More" items={items} {...over}>
        {over.children ?? <span aria-hidden="true" />}
      </Menu>
      <button type="button">After</button>
    </div>,
  );
  return runs;
}

const trigger = () => screen.getByRole("button", { name: "More" });
const menu = () => screen.queryByRole("menu");
const items = () => screen.getAllByRole("menuitem");
const focused = () => document.activeElement?.textContent;
const press = (key: string) => fireEvent.keyDown(document.activeElement!, { key });

describe("Menu", () => {
  it("is a button that names its popup and says whether it is open", () => {
    show();
    expect(trigger().getAttribute("aria-haspopup")).toBe("menu");
    expect(trigger().getAttribute("aria-expanded")).toBe("false");
    expect(menu()).toBeNull();

    fireEvent.click(trigger());

    expect(trigger().getAttribute("aria-expanded")).toBe("true");
    expect(menu()!.getAttribute("aria-label")).toBe("More");
    expect(items().map((item) => item.textContent)).toEqual(["First", "Second", "Third"]);

    fireEvent.click(trigger());

    expect(trigger().getAttribute("aria-expanded")).toBe("false");
    expect(menu()).toBeNull();
  });

  it("focuses the first item when it opens", () => {
    show();
    fireEvent.click(trigger());
    expect(focused()).toBe("First");
  });

  it("moves with the arrow keys and wraps at both ends", () => {
    show();
    fireEvent.click(trigger());

    press("ArrowDown");
    expect(focused()).toBe("Second");
    press("ArrowDown");
    press("ArrowDown");
    expect(focused()).toBe("First");
    press("ArrowUp");
    expect(focused()).toBe("Third");
    press("ArrowUp");
    expect(focused()).toBe("Second");
  });

  it("jumps to the ends with Home and End", () => {
    show();
    fireEvent.click(trigger());

    press("End");
    expect(focused()).toBe("Third");
    press("Home");
    expect(focused()).toBe("First");
  });

  it("closes on Escape and gives the focus back to its button, without passing the key on", () => {
    show();
    const outer = vi.fn();
    window.addEventListener("keydown", outer);
    fireEvent.click(trigger());

    press("Escape");

    window.removeEventListener("keydown", outer);
    expect(menu()).toBeNull();
    expect(document.activeElement).toBe(trigger());
    expect(outer).not.toHaveBeenCalled();
  });

  it("closes on Escape from anywhere, unless something in front of it took the key", () => {
    show();
    fireEvent.click(trigger());
    const after = screen.getByRole("button", { name: "After" });
    after.focus();
    const claim = (event: KeyboardEvent) => event.preventDefault();
    document.addEventListener("keydown", claim);
    press("Escape");
    document.removeEventListener("keydown", claim);
    expect(menu()).not.toBeNull();
    press("Escape");
    expect(menu()).toBeNull();
    expect(document.activeElement).toBe(trigger());
  });

  it("closes on Tab and leaves the key to move the focus on from its button", () => {
    show();
    fireEvent.click(trigger());

    const moved = fireEvent.keyDown(document.activeElement!, { key: "Tab" });

    expect(menu()).toBeNull();
    expect(moved).toBe(true);
    expect(document.activeElement).toBe(trigger());
  });

  it("closes when the pointer is pressed outside and stays open for a press inside", () => {
    show();
    fireEvent.click(trigger());

    fireEvent.pointerDown(items()[1]);
    expect(menu()).not.toBeNull();

    fireEvent.pointerDown(screen.getByRole("button", { name: "After" }));
    expect(menu()).toBeNull();
    expect(trigger().getAttribute("aria-expanded")).toBe("false");
  });

  it("runs the chosen item once, closed and with the focus back on its button", () => {
    const runs = show();
    fireEvent.click(trigger());
    runs.second.mockImplementation(() => {
      expect(document.activeElement).toBe(trigger());
    });

    fireEvent.click(items()[1]);

    expect(runs.second).toHaveBeenCalledTimes(1);
    expect(runs.first).not.toHaveBeenCalled();
    expect(menu()).toBeNull();
  });

  it("keeps every item out of the tab order, with its description when it has one", () => {
    show();
    fireEvent.click(trigger());
    expect(items().map((item) => item.tabIndex)).toEqual([-1, -1, -1]);
    expect(items().map((item) => item.getAttribute("aria-description"))).toEqual([null, null, "The third one"]);
    expect(items().every((item) => item.getAttribute("type") === "button")).toBe(true);
  });

  it("draws a separator before a separated item and a footer line when given one", () => {
    show({ footer: "Opens the file. Iqleb doesn’t change it.", wide: true });
    fireEvent.click(trigger());

    const children = [...menu()!.children].map((child) => (child.firstElementChild ?? child).getAttribute("role") ?? child.tagName);
    expect(children).toEqual(["menuitem", "menuitem", "separator", "menuitem"]);
    const pop = menu()!.closest(".menu__pop")!;
    expect(pop.querySelector(".menu__foot")!.textContent).toBe("Opens the file. Iqleb doesn’t change it.");
    expect(pop.hasAttribute("data-wide")).toBe(true);
  });

  it("has no footer and the narrow width unless asked", () => {
    show();
    fireEvent.click(trigger());
    expect(menu()!.hasAttribute("aria-describedby")).toBe(false);
    expect(document.querySelector(".menu__foot")).toBeNull();
    expect(document.querySelector(".menu__pop")!.hasAttribute("data-wide")).toBe(false);
  });

  it("shows a labelled button's own text as its name", () => {
    show({ label: undefined, className: "small", children: "Open with" });
    const button = screen.getByRole("button", { name: "Open with" });
    expect(button.hasAttribute("aria-label")).toBe(false);
    fireEvent.click(button);
    expect(focused()).toBe("First");
  });

  it("keeps the popup with its button in the page", () => {
    show();
    fireEvent.click(trigger());

    expect(menu()!.closest(".menu")!.contains(trigger())).toBe(true);
  });
});
