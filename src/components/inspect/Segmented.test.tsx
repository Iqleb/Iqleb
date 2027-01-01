import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Segmented } from "./Segmented";

const VIEWS = [
  { value: "result", label: "Result" },
  { value: "original", label: "Original" },
  { value: "both", label: "Side by side" },
] as const;
type View = (typeof VIEWS)[number]["value"];

const onChange = vi.fn();

function Host({ start = "result" }: { start?: View }) {
  const [view, setView] = useState<View>(start);
  return (
    <Segmented
      label="View"
      items={VIEWS}
      value={view}
      onChange={(next) => {
        onChange(next);
        setView(next);
      }}
    />
  );
}

const radios = () => screen.getAllByRole("radio");
const checked = () => radios().find((radio) => radio.getAttribute("aria-checked") === "true")!;
const press = (key: string) => fireEvent.keyDown(document.activeElement!, { key, code: key });
const start = (view?: View) => {
  render(<Host start={view} />);
  checked().focus();
};

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("Segmented", () => {
  it("is a named radio group whose items have a role, a name and a checked state", () => {
    start("original");
    expect(screen.getByRole("radiogroup", { name: "View" }).className).toBe("seg");
    expect(radios().map((radio) => [radio.tagName, radio.className, radio.textContent, radio.getAttribute("aria-checked")])).toEqual([
      ["BUTTON", "seg__item", "Result", "false"],
      ["BUTTON", "seg__item", "Original", "true"],
      ["BUTTON", "seg__item", "Side by side", "false"],
    ]);
    expect(screen.getByRole("radio", { name: "Original", checked: true })).toBeTruthy();
  });

  it("keeps one tab stop, on the checked item", () => {
    start("both");
    expect(radios().map((radio) => radio.tabIndex)).toEqual([-1, -1, 0]);
    press("Home");
    expect(radios().map((radio) => radio.tabIndex)).toEqual([0, -1, -1]);
  });

  it("selects the next item with ArrowRight and the previous with ArrowLeft, and focus follows", () => {
    start();
    press("ArrowRight");
    expect(checked().textContent).toBe("Original");
    expect(document.activeElement).toBe(checked());
    press("ArrowLeft");
    expect(checked().textContent).toBe("Result");
    expect(document.activeElement).toBe(checked());
    expect(onChange.mock.calls).toEqual([["original"], ["result"]]);
  });

  it("selects an item by a click", () => {
    start();
    fireEvent.click(screen.getByRole("radio", { name: "Side by side" }));
    expect(checked().textContent).toBe("Side by side");
  });
});
