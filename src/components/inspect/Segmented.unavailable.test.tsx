import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Segmented } from "./Segmented";

afterEach(cleanup);

const onChange = vi.fn();
const ITEMS = [
  { value: "stored", label: "As stored" },
  { value: "written", label: "As written", unavailable: "Reading the file as written" },
] as const;

describe("a segmented item that is not available yet", () => {
  it("stays in the group, disabled for assistive technology, with its reason", () => {
    render(<Segmented label="View" items={ITEMS} value="stored" onChange={onChange} />);
    const written = screen.getByRole("radio", { name: "As written" });
    expect(written.getAttribute("aria-disabled")).toBe("true");
    expect(written.getAttribute("aria-description")).toBe("Reading the file as written");
    expect(written.hasAttribute("disabled")).toBe(false);
    expect(screen.getByRole("radio", { name: "As stored" }).hasAttribute("aria-disabled")).toBe(false);
  });

  it("is not chosen by a click or by the arrow keys, but takes focus so its reason can be read", () => {
    onChange.mockClear();
    render(<Segmented label="View" items={ITEMS} value="stored" onChange={onChange} />);
    const written = screen.getByRole("radio", { name: "As written" });
    fireEvent.click(written);
    screen.getByRole("radio", { name: "As stored" }).focus();
    fireEvent.keyDown(document.activeElement!, { key: "ArrowRight" });
    expect(onChange).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(written);
  });
});
