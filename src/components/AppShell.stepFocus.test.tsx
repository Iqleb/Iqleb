import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { newConversion } from "../sessions/conversions";
import { runRows } from "../sessions/runRows";
import type { Phase } from "../state";
import { inspection } from "../testing/inspection";
import { InspectShell } from "../testing/inspectShell";

afterEach(cleanup);

const open = (id: string, at: number) => {
  const phase: Phase = { name: "ready", path: `/d/${id}.csv`, info: inspection(), sheet: null };
  return { ...newConversion(id, at), phase };
};
const FILES = [open("orders", 2), open("stock", 1)];

function OpenFiles() {
  const [selected, setSelected] = useState("orders");
  const { phase } = FILES.find(({ id }) => id === selected)!;
  return (
    <InspectShell
      phase={phase}
      runs={{ rows: runRows(FILES, selected, [], "parquet"), openId: selected, now: 3, open: true, onToggle: () => {}, onSelect: (row) => setSelected(row.id), onClear: () => Promise.resolve(false) }}
    >
      {selected === "orders" && <button type="button">Only in orders</button>}
      <button type="button" data-focus="file">Convert</button>
    </InspectShell>
  );
}

describe("Alt+Down from one open file to another", () => {
  const step = () => act(() => void fireEvent.keyDown(document.activeElement!, { key: "ArrowDown", code: "ArrowDown", altKey: true }));

  it("moves focus to Convert when the control that held it is gone", () => {
    render(<OpenFiles />);
    screen.getByRole("button", { name: "Only in orders" }).focus();
    step();
    expect(screen.queryByRole("button", { name: "Only in orders" })).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Convert" }));
  });

  it("leaves focus on a row of the list", () => {
    render(<OpenFiles />);
    const row = document.querySelector<HTMLElement>('[data-run="orders"]')!;
    row.focus();
    step();
    expect(document.querySelector('[data-run="stock"]')?.getAttribute("aria-current")).toBe("true");
    expect(document.activeElement).toBe(row);
  });

  it("does not move focus when the shown conversion only leaves the list", () => {
    const shell = (selected: string) => (
      <InspectShell
        phase={FILES[0].phase}
        runs={{ rows: runRows(FILES, selected, [], "parquet"), openId: selected, now: 3, open: true, onToggle: () => {}, onSelect: () => {}, onClear: () => Promise.resolve(false) }}
      >
        <button type="button" data-focus="file">Convert</button>
      </InspectShell>
    );
    const { rerender } = render(shell("orders"));
    rerender(shell("gone"));
    expect(document.activeElement).toBe(document.body);
    rerender(shell("orders"));
    expect(document.activeElement).toBe(document.body);
  });
});
