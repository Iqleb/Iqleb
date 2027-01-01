import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AdjustPopover, type SavePreset } from "./AdjustPopover";

afterEach(cleanup);

function renderNaming(onSavePreset: SavePreset) {
  render(
    <AdjustPopover from="CSV" to="Parquet" rows={[]} set={["zstdLevel"]} naming onReset={vi.fn()} onClose={vi.fn()} onSavePreset={onSavePreset}>
      {null}
    </AdjustPopover>,
  );
  return screen.getByRole("textbox");
}

const described = (input: HTMLElement) => document.getElementById(input.getAttribute("aria-describedby") ?? "")?.textContent;

describe("preset name in Adjust", () => {
  it.each(["empty", "taken", "newer"] as const)("marks a %s name invalid and ties it to the reason until the next edit", (problem) => {
    const input = renderNaming(() => ({ problem }));
    expect(input.hasAttribute("aria-invalid")).toBe(false);
    fireEvent.keyDown(input, { key: "Enter" });
    expect(input.getAttribute("aria-invalid")).toBe("true");
    expect(described(input)).toBeTruthy();
    fireEvent.change(input, { target: { value: "x" } });
    expect(input.hasAttribute("aria-invalid")).toBe(false);
    expect(input.hasAttribute("aria-describedby")).toBe(false);
  });

  it("does not save on the Enter that ends a text composition", () => {
    const save = vi.fn(() => ({ id: "a" }));
    const input = renderNaming(save);
    fireEvent.keyDown(input, { key: "Enter", isComposing: true });
    expect(save).not.toHaveBeenCalled();
    fireEvent.keyDown(input, { key: "Enter" });
    expect(save).toHaveBeenCalledTimes(1);
  });
});
