import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../hooks/useI18n";
import { makeTranslator } from "../i18n";
import type { RunRow } from "../sessions/runRows";
import type { Phase } from "../state";
import { settingsControl } from "../testing/settingsControl";
import { AppShell } from "./AppShell";

const t = makeTranslator("en");
const onOpen = vi.fn();
const setIslandWidth = vi.fn();
const run = (id: string, selected: boolean): RunRow => ({
  id,
  name: `${id}.csv`,
  to: "parquet",
  status: "done",
  failures: false,
  at: 0,
  selected,
  conversionId: id,
  entry: null,
});

function renderShell(frame: number, list: boolean, islandWidths = { list: 240, panel: 380 }) {
  window.innerWidth = frame;
  return render(
    <I18nContext.Provider value={t}>
      <AppShell
        phase={{ name: "ready", path: "/data/orders.csv" } as Phase}
        dragging={false}
        settings={settingsControl({ islandWidths, setIslandWidth })}
        onOpen={onOpen}
        onOpenFolder={vi.fn()}
        onNew={vi.fn()}
        runs={{ rows: [run("orders", true), run("clients", false)], openId: "orders", now: 0, open: list, onToggle: vi.fn(), onSelect: vi.fn(), onClear: vi.fn() }}
      >
        <button type="button">In the stage</button>
      </AppShell>
    </I18nContext.Provider>,
  );
}

const openSettings = () => fireEvent.click(screen.getByRole("button", { name: t("settings") }));
const separators = () => screen.queryAllByRole("separator").map((handle) => handle.getAttribute("aria-label"));
const body = (container: HTMLElement) => container.querySelector<HTMLElement>(".frame__body")!;
const islands = (container: HTMLElement) =>
  [...body(container).children].map((child) => `${child.tagName.toLowerCase()}${child.querySelector("[role=separator]") ? " with a handle" : ""}`);
const widths = (container: HTMLElement) => [
  body(container).style.getPropertyValue("--list-w"),
  body(container).style.getPropertyValue("--panel-w"),
];

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  window.innerWidth = 1024;
});

describe("the width handles in the shell", () => {
  it("puts one in the Conversions list and one in the end panel", () => {
    const { container } = renderShell(1440, true);
    expect(islands(container)).toEqual(["nav with a handle", "div"]);
    openSettings();
    expect(islands(container)).toEqual(["nav with a handle", "div", "aside with a handle"]);
    expect(separators()).toEqual([t("widthList"), t("widthPanel")]);
  });

  it("draws the saved widths on the two islands", () => {
    const { container } = renderShell(1920, true, { list: 300, panel: 420 });
    expect(widths(container)).toEqual(["300px", ""]);
    openSettings();
    expect(widths(container)).toEqual(["300px", "420px"]);
    expect(screen.getAllByRole("separator").map((handle) => handle.getAttribute("aria-valuenow"))).toEqual(["300", "420"]);
  });

  it("draws no handle without an island beside the stage", () => {
    const { container } = renderShell(1440, false);
    expect(separators()).toEqual([]);
    expect(widths(container)).toEqual(["", ""]);
  });

  it("draws no list handle where the list has given way to an open panel", () => {
    const { container } = renderShell(1279, true);
    expect(separators()).toEqual([t("widthList")]);
    openSettings();
    expect(separators()).toEqual([t("widthPanel")]);
    expect(widths(container)).toEqual(["", "380px"]);
  });

  it.each([880, 899, 560, 320])("draws no handle and sets no width in a %ipx frame", (frame) => {
    const { container } = renderShell(frame, true, { list: 300, panel: 420 });
    openSettings();
    expect(separators()).toEqual([]);
    expect(widths(container)).toEqual(["", ""]);
  });

  it("drops the handles when the window narrows under 900px and draws them again above it", () => {
    renderShell(1440, true);
    expect(separators()).toEqual([t("widthList")]);
    window.innerWidth = 880;
    act(() => void window.dispatchEvent(new Event("resize")));
    expect(separators()).toEqual([]);
    window.innerWidth = 900;
    act(() => void window.dispatchEvent(new Event("resize")));
    expect(separators()).toEqual([t("widthList")]);
  });

  it("does not let the list take the stage under 480px beside the panel", () => {
    const { container } = renderShell(1280, true, { list: 440, panel: 380 });
    openSettings();
    const [list] = screen.getAllByRole("separator");
    expect(list.getAttribute("aria-valuemax")).toBe("388");
    expect(widths(container)).toEqual(["388px", "380px"]);
    fireEvent.keyDown(list, { key: "End" });
    expect(setIslandWidth).toHaveBeenLastCalledWith("list", 388, true);
    expect(1280 - 16 - (388 + 8) - (380 + 8)).toBe(480);
  });

  it("keeps each key step through the settings", () => {
    renderShell(1440, true);
    const list = screen.getByRole("separator");
    fireEvent.keyDown(list, { key: "ArrowRight" });
    expect(setIslandWidth.mock.calls).toEqual([["list", 256, true]]);
  });

  it("lies inside the landmark of the island it resizes, between that island's controls and the stage", () => {
    const { container } = renderShell(1440, true);
    openSettings();
    const [list, panel] = screen.getAllByRole("separator");
    expect(list.closest("nav")).toBe(screen.getByRole("navigation", { name: t("conversions") }));
    expect(panel.closest("aside")).toBe(screen.getByRole("complementary"));
    const stops = [...container.querySelectorAll<HTMLElement>(".frame__body :is(button, select, [tabindex])")].filter((stop) => stop.tabIndex === 0);
    const [first, last] = [stops.indexOf(list), stops.indexOf(panel)];
    expect(stops.slice(0, first).every((stop) => stop.closest("nav"))).toBe(true);
    expect(stops.slice(first + 1, last).every((stop) => stop.closest("main"))).toBe(true);
    expect(stops.slice(last + 1).every((stop) => stop.closest("aside"))).toBe(true);
  });

  it("is reached by Tab in document order and skipped by F6", () => {
    const { container } = renderShell(1440, true);
    openSettings();
    const order = [...container.querySelectorAll<HTMLElement>("[data-region], [role=separator]")].map(
      (element) => element.getAttribute("data-region") ?? "handle",
    );
    expect(order).toEqual(["topbar", "runlist", "handle", "stage", "panel", "handle", "status"]);
    expect(screen.getAllByRole("separator").every((handle) => handle.tabIndex === 0)).toBe(true);
    screen.getByRole("navigation", { name: t("conversions") }).querySelector<HTMLElement>("[data-run]")!.focus();
    const stops: (string | null)[] = [];
    for (let step = 0; step < 6; step += 1) {
      fireEvent.keyDown(window, { key: "F6", code: "F6" });
      stops.push(document.activeElement!.closest("[data-region]")?.getAttribute("data-region") ?? null);
      expect(document.activeElement!.getAttribute("role")).not.toBe("separator");
    }
    expect(stops).toEqual(["stage", "panel", "status", "topbar", "runlist", "stage"]);
  });

  it("keeps its arrow keys from the shell's shortcuts and lets the others through", () => {
    renderShell(1440, true);
    const list = screen.getByRole("separator");
    list.focus();
    fireEvent.keyDown(list, { key: "o", code: "KeyO", ctrlKey: true });
    expect(onOpen).toHaveBeenCalledOnce();
    const seen = vi.fn();
    window.addEventListener("keydown", seen);
    fireEvent.keyDown(list, { key: "Enter", code: "Enter" });
    fireEvent.keyDown(list, { key: "ArrowLeft", code: "ArrowLeft" });
    window.removeEventListener("keydown", seen);
    expect(seen).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(list);
  });
});
