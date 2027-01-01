import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PlanControl, type Plan } from "./ActionBar";
import { NoticeToken } from "./NoticeToken";
import { TargetList } from "./TargetList";

const plan: Plan = {
  parts: [{ id: "format", text: "Snappy", set: false, said: "Snappy" }],
  name: "Adjust",
  from: "CSV",
  to: "Parquet",
  rows: [],
  set: ["zstdLevel"],
  onReset: vi.fn(),
  settings: null,
};

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

function controlled(trigger: HTMLElement) {
  expect(trigger.getAttribute("aria-expanded")).toBe("false");
  expect(trigger.hasAttribute("aria-controls")).toBe(false);
  fireEvent.click(trigger);
  expect(trigger.getAttribute("aria-expanded")).toBe("true");
  return document.getElementById(trigger.getAttribute("aria-controls") ?? "");
}

describe("bar disclosures", () => {
  it("ties the plan line to its Adjust dialog while it is open", () => {
    render(<PlanControl plan={plan} />);
    const line = screen.getByRole("button", { name: "Adjust" });
    expect(controlled(line)?.getAttribute("role")).toBe("dialog");
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(line);
    expect(line.hasAttribute("aria-controls")).toBe(false);
  });

  it("ties the notice token to its popover while it is open", () => {
    render(<NoticeToken notices={[{ id: "a", title: "Dates" }]} />);
    const token = screen.getByRole("button");
    const popover = controlled(token);
    expect(popover?.getAttribute("role")).toBe("dialog");
    fireEvent.keyDown(popover!, { key: "Escape" });
    expect(document.activeElement).toBe(token);
    expect(token.hasAttribute("aria-controls")).toBe(false);
  });

  it("ties the target button to its list while it is open", () => {
    render(<TargetList targets={[{ value: "csv", label: "CSV" }]} target="csv" setTarget={vi.fn()} />);
    const button = screen.getByRole("button");
    const list = controlled(button);
    expect(list?.getAttribute("role")).toBe("listbox");
    fireEvent.keyDown(list!, { key: "Escape" });
    expect(document.activeElement).toBe(button);
    expect(button.hasAttribute("aria-controls")).toBe(false);
  });
});
