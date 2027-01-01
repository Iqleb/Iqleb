import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../hooks/useI18n";
import { makeTranslator } from "../i18n";
import type { RunRow } from "../sessions/runRows";
import type { Phase } from "../state";
import { settingsControl } from "../testing/settingsControl";
import { AppShell } from "./AppShell";

const appWindow = vi.hoisted(() => ({
  setTitle: vi.fn(() => Promise.resolve()),
  isMaximized: vi.fn(() => Promise.resolve(false)),
  onResized: vi.fn(() => Promise.resolve(() => {})),
}));

vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => appWindow }));

HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
  this.setAttribute("open", "");
};
HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) {
  if (!this.open) return;
  this.removeAttribute("open");
  this.dispatchEvent(new Event("close"));
};

const t = makeTranslator("en");
const onNew = vi.fn();
const row = (over: Partial<RunRow> = {}): RunRow => ({
  id: "c1",
  name: "orders.csv",
  to: "parquet",
  status: "done",
  failures: false,
  at: 1,
  selected: true,
  conversionId: "c1",
  entry: null,
  ...over,
});

function Host({ start }: { start: Phase["name"] }) {
  const [phase, setPhase] = useState({ name: start } as Phase);
  const idle = phase.name === "idle";
  const rows = start === "idle" ? [] : [row({ selected: !idle })];
  return (
    <I18nContext.Provider value={t}>
      <AppShell
        phase={phase}
        dragging={false}
        settings={settingsControl({
          routes: { csv: { to: "parquet", updatedAt: 1, onDrop: true } },
        })}
        firstLight={{ loaded: true, seen: true, onSeen: vi.fn() }}
        onOpen={vi.fn()}
        onOpenFolder={vi.fn()}
        onNew={() => {
          onNew();
          setPhase({ name: "idle" });
        }}
        runs={{ rows, openId: "open", now: 2, open: true, onToggle: vi.fn(), onSelect: vi.fn(), onClear: vi.fn() }}
      >
        {!idle && <p>orders.csv is open</p>}
      </AppShell>
    </I18nContext.Provider>
  );
}

const mark = () => screen.getByRole("button", { name: t("startScreenName") });
const openFiles = () => screen.getByRole("button", { name: t("startOpenFiles") });
const panel = () => screen.queryByRole("complementary");

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("the mark opens the start screen", () => {
  it("leaves the open file for the start screen, keeps its row in the list and focuses Open files", () => {
    render(<Host start="ready" />);
    expect(screen.queryByRole("button", { name: t("startOpenFiles") })).toBeNull();
    fireEvent.click(mark());
    expect(onNew).toHaveBeenCalledOnce();
    expect(screen.queryByText("orders.csv is open")).toBeNull();
    expect(document.activeElement).toBe(openFiles());
    const list = screen.getByRole("navigation", { name: t("conversions") });
    expect(list.textContent).toContain("orders");
    expect(document.querySelector(".light")).not.toBeNull();
    expect(document.querySelector(".start__ondrop")?.textContent).toBe(
      "A CSV file converts to Parquet as soon as it’s dropped.",
    );
  });

  it("works while a conversion runs, like New conversion", () => {
    render(<Host start="converting" />);
    fireEvent.click(mark());
    expect(document.activeElement).toBe(openFiles());
  });

  it("keeps Open files live beside Settings on the start screen and closes Settings on the mark", () => {
    render(<Host start="idle" />);
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    expect(panel()).toBeTruthy();
    expect(openFiles()).toBeTruthy();
    fireEvent.click(mark());
    expect(panel()).toBeNull();
    expect(document.activeElement).toBe(openFiles());
    expect(screen.getByRole("button", { name: t("settings") }).getAttribute("aria-pressed")).toBe("false");
  });

  it("closes a page of Settings and the Help panel with a file open", () => {
    render(<Host start="ready" />);
    fireEvent.click(screen.getByRole("button", { name: t("help") }));
    expect(panel()?.getAttribute("aria-label")).toBe(t("helpTitle"));
    fireEvent.click(mark());
    expect(panel()).toBeNull();
    expect(document.activeElement).toBe(openFiles());
  });

  it("closes the search before it leaves", () => {
    render(<Host start="ready" />);
    fireEvent.click(screen.getAllByRole("button", { name: t("searchPlaceholder") })[0]);
    expect(screen.getByRole("dialog")).toBeTruthy();
    fireEvent.click(mark());
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(openFiles());
  });

  it("only focuses Open files when the start screen is already showing", () => {
    render(<Host start="idle" />);
    screen.getByRole("button", { name: t("help") }).focus();
    fireEvent.click(mark());
    expect(panel()).toBeNull();
    expect(document.activeElement).toBe(openFiles());
  });
});
