import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TabList } from "./TabList";

const TABS = [
  { value: "settings", label: "Settings" },
  { value: "changes", label: "Changes 2" },
  { value: "file", label: "File" },
] as const;
type Tab = (typeof TABS)[number]["value"];

const onChange = vi.fn();

function Host({ start = "settings" }: { start?: Tab }) {
  const [tab, setTab] = useState<Tab>(start);
  return (
    <>
      <TabList
        id="inspect"
        label="Inspect"
        items={TABS}
        value={tab}
        onChange={(next) => {
          onChange(next);
          setTab(next);
        }}
      />
      <button type="button">After</button>
    </>
  );
}

const tabs = () => screen.getAllByRole("tab");
const selected = () => tabs().find((tab) => tab.getAttribute("aria-selected") === "true")!;
const press = (key: string) => fireEvent.keyDown(document.activeElement!, { key, code: key });
const start = (tab?: Tab) => {
  render(<Host start={tab} />);
  selected().focus();
};

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("TabList", () => {
  it("is a named tab list whose tabs have a role, a name and a selected state", () => {
    start("changes");
    expect(screen.getByRole("tablist", { name: "Inspect" }).className).toBe("tabs");
    expect(tabs().map((tab) => [tab.tagName, tab.id, tab.textContent, tab.getAttribute("aria-selected"), tab.getAttribute("aria-controls")])).toEqual([
      ["BUTTON", "inspect-settings", "Settings", "false", "inspect-panel"],
      ["BUTTON", "inspect-changes", "Changes 2", "true", "inspect-panel"],
      ["BUTTON", "inspect-file", "File", "false", "inspect-panel"],
    ]);
    expect(screen.getByRole("tab", { name: "Changes 2", selected: true })).toBeTruthy();
  });

  it("keeps one tab stop, on the selected tab, so Tab leaves the list in one press", () => {
    start("file");
    expect(tabs().map((tab) => tab.tabIndex)).toEqual([-1, -1, 0]);
    const stops = [...document.querySelectorAll<HTMLElement>("button")].filter((button) => button.tabIndex === 0);
    expect(stops.map((button) => button.textContent)).toEqual(["File", "After"]);
    expect(press("Tab")).toBe(true);
    expect(selected().getAttribute("data-nav")).toBe("tab");
    expect(document.querySelectorAll('[data-nav="tab"]')).toHaveLength(1);
  });

  it("selects the next tab with ArrowRight and the previous with ArrowLeft, and focus follows", () => {
    start();
    press("ArrowRight");
    expect(selected().textContent).toBe("Changes 2");
    expect(document.activeElement).toBe(selected());
    press("ArrowLeft");
    expect(selected().textContent).toBe("Settings");
    expect(document.activeElement).toBe(selected());
    expect(onChange.mock.calls).toEqual([["changes"], ["settings"]]);
  });

  it("selects a tab on click and moves the single tab stop to it", () => {
    start();
    fireEvent.click(screen.getByRole("tab", { name: "File" }));
    expect(onChange.mock.calls).toEqual([["file"]]);
    expect(tabs().map((tab) => tab.tabIndex)).toEqual([-1, -1, 0]);
  });
});
