import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Segmented } from "./Segmented";

const ITEMS = [
  { value: "stored", label: "Stored" },
  { value: "written", label: "Written", unavailable: "Still reading" },
];

afterEach(() => {
  cleanup();
  document.documentElement.removeAttribute("dir");
});

describe.each([
  ["ltr", "ArrowRight", "ArrowLeft"],
  ["rtl", "ArrowLeft", "ArrowRight"],
])("arrows past an unavailable segment in a %s window", (dir, forward, back) => {
  it.each(["forward", "back"])("leaves it again going %s", (way) => {
    document.documentElement.dir = dir;
    const onChange = vi.fn();
    render(<Segmented label="View" items={ITEMS} value="stored" onChange={onChange} />);
    const [stored, written] = screen.getAllByRole("radio");
    stored.focus();
    fireEvent.keyDown(stored, { key: forward });
    expect(document.activeElement).toBe(written);
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.keyDown(written, { key: way === "forward" ? forward : back });
    expect(document.activeElement).toBe(stored);
  });
});
