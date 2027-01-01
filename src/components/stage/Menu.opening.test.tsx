import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Menu } from "./Menu";

const ITEMS = [
  { id: "a", label: "First", run: vi.fn() },
  { id: "b", label: "Last", run: vi.fn() },
];

afterEach(cleanup);

describe("opening a menu", () => {
  const show = () => {
    render(
      <Menu className="small" items={ITEMS}>
        More
      </Menu>,
    );
    return screen.getByRole("button", { name: "More" });
  };

  it.each([
    ["ArrowDown", "First"],
    ["ArrowUp", "Last"],
  ])("opens from its button with %s and focuses the %s item", (key, item) => {
    const trigger = show();
    trigger.focus();
    expect(fireEvent.keyDown(trigger, { key })).toBe(false);
    expect(document.activeElement?.textContent).toBe(item);
  });

  it("names the list it controls only while open", () => {
    const trigger = show();
    expect(trigger.hasAttribute("aria-controls")).toBe(false);
    fireEvent.click(trigger);
    expect(document.getElementById(trigger.getAttribute("aria-controls") ?? "")).toBe(screen.getByRole("menu"));
  });
});
