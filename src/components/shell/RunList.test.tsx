import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import type { RunRow, RunStatus } from "../../sessions/runRows";
import { RunList } from "./RunList";

afterEach(cleanup);

const at = (day: number, hour = 12) => new Date(2026, 10, day, hour).getTime();
const NOW = at(30, 15);

const row = (id: string, status: RunStatus, when: number, over: Partial<RunRow> = {}): RunRow => ({
  id,
  name: `${id}.csv`,
  to: "parquet",
  status,
  failures: false,
  at: when,
  selected: false,
  conversionId: null,
  entry: null,
  ...over,
});

const ROWS = [
  row("live", "converting", at(30, 14), { conversionId: "c1" }),
  row("wait", "waiting", at(30, 13), { conversionId: "c2", selected: true }),
  row("done", "done", at(30, 9)),
  row("failed", "failed", at(29)),
  row("stopped", "stopped", at(18)),
];

function renderList(lang: Lang = "en", rows = ROWS) {
  const onSelect = vi.fn();
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <RunList rows={rows} openId="wait" now={NOW} onSelect={onSelect} />
    </I18nContext.Provider>,
  );
  return onSelect;
}

const buttons = () => within(screen.getByRole("navigation")).getAllByRole("button");

describe("RunList", () => {
  it("is the Conversions navigation, a region of its own", () => {
    renderList();
    const list = screen.getByRole("navigation", { name: "Conversions" });
    expect(list.getAttribute("data-region")).toBe("runlist");
  });

  it("groups the rows by day against the clock it is given", () => {
    renderList();
    const groups = screen.getAllByRole("region").map((group) => [
      within(group).getByRole("heading", { level: 2 }).textContent,
      within(group).getAllByRole("button").map((button) => button.getAttribute("data-run")),
    ]);
    expect(groups).toEqual([
      ["Today", ["live", "wait", "done"]],
      ["Yesterday", ["failed"]],
      ["18 Nov", ["stopped"]],
    ]);
  });

  it("names each row by its file, format and state", () => {
    renderList();
    expect(buttons().map((button) => button.textContent)).toEqual([
      "live.csvParquetConverting",
      "wait.csvParquetWaiting",
      "done.csvParquetDone",
      "failed.csvParquetFailed",
      "stopped.csvParquetStopped",
    ]);
  });

  it("draws a mark for a failure only", () => {
    renderList();
    expect(buttons().map((button) => button.querySelector(".icon")?.className ?? null)).toEqual([
      null,
      null,
      null,
      "icon icon--circle-x runlist__mark",
      null,
    ]);
    expect(buttons()[3].querySelector(".icon")?.getAttribute("aria-hidden")).toBe("true");
  });

  it("marks the selected row as current and makes it the one tab stop", () => {
    renderList();
    expect(buttons().map((button) => button.getAttribute("aria-current"))).toEqual([null, "true", null, null, null]);
    expect(buttons().map((button) => button.tabIndex)).toEqual([-1, 0, -1, -1, -1]);
  });

  it("makes the first row the tab stop when none is selected", () => {
    renderList("en", [row("a", "done", at(30)), row("b", "done", at(29))]);
    expect(buttons().map((button) => button.tabIndex)).toEqual([0, -1]);
  });

  it("selects the row that is activated", () => {
    const onSelect = renderList();
    fireEvent.click(buttons()[2]);
    expect(onSelect).toHaveBeenCalledWith(ROWS[2]);
  });

  it("moves focus with the arrow keys, Home and End, across day groups", () => {
    renderList();
    const list = buttons();
    list[1].focus();
    fireEvent.keyDown(list[1], { key: "ArrowDown" });
    expect(document.activeElement).toBe(list[2]);
    fireEvent.keyDown(list[2], { key: "ArrowDown" });
    expect(document.activeElement).toBe(list[3]);
    fireEvent.keyDown(list[3], { key: "End" });
    expect(document.activeElement).toBe(list[4]);
    fireEvent.keyDown(list[4], { key: "ArrowDown" });
    expect(document.activeElement).toBe(list[4]);
    fireEvent.keyDown(list[4], { key: "Home" });
    expect(document.activeElement).toBe(list[0]);
    fireEvent.keyDown(list[0], { key: "ArrowUp" });
    expect(document.activeElement).toBe(list[0]);
  });

  it("keeps the tab stop on the row that has the focus, and gives it back to the selected one", () => {
    renderList();
    const list = buttons();
    act(() => list[1].focus());
    fireEvent.keyDown(list[1], { key: "End" });
    expect(list.map((button) => button.tabIndex)).toEqual([-1, -1, -1, -1, 0]);
    act(() => list[4].blur());
    expect(list.map((button) => button.tabIndex)).toEqual([-1, 0, -1, -1, -1]);
  });

  it("keeps the focus on a row when midnight moves its day group", () => {
    const listAt = (now: number) => (
      <I18nContext.Provider value={makeTranslator("en")}>
        <RunList rows={ROWS} openId="wait" now={now} onSelect={() => {}} />
      </I18nContext.Provider>
    );
    const { rerender } = render(listAt(at(30, 23)));
    const before = buttons();
    act(() => before[2].focus());
    rerender(listAt(at(31, 0)));
    expect(screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent)).toEqual(["Yesterday", "29 Nov", "18 Nov"]);
    expect(buttons()).toEqual(before);
    expect(document.activeElement).toBe(before[2]);
  });

  it("keeps the focus on a row when a conversion starts after midnight, before the clock is read again", () => {
    const late = row("late", "done", at(30, 23));
    const early = row("early", "converting", at(31, 0));
    const listAt = (rows: RunRow[], now: number) => (
      <I18nContext.Provider value={makeTranslator("en")}>
        <RunList rows={rows} openId="late" now={now} onSelect={() => {}} />
      </I18nContext.Provider>
    );
    const { rerender } = render(listAt([late], at(30, 23)));
    const [focused] = buttons();
    act(() => focused.focus());
    rerender(listAt([early, late], at(30, 23)));
    expect(document.activeElement).toBe(focused);
    rerender(listAt([early, late], at(31, 0)));
    expect(screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent)).toEqual(["Today", "Yesterday"]);
    expect(document.activeElement).toBe(focused);
  });

  it("leaves Alt and arrow to the selection shortcut", () => {
    renderList();
    const list = buttons();
    list[1].focus();
    expect(fireEvent.keyDown(list[1], { key: "ArrowDown", altKey: true })).toBe(true);
    expect(document.activeElement).toBe(list[1]);
  });

  it("speaks Arabic states and keeps the format left to right", () => {
    renderList("ar");
    expect(screen.getByRole("navigation", { name: "التحويلات" })).toBeTruthy();
    expect(buttons().map((button) => button.querySelector(".visually-hidden")?.textContent)).toEqual([
      "جارٍ التحويل",
      "في الانتظار",
      "تم",
      "فشل",
      "متوقف",
    ]);
    expect(buttons()[0].querySelector(".runlist__to")?.getAttribute("dir")).toBe("ltr");
    expect(screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent).slice(0, 2)).toEqual([
      "اليوم",
      "أمس",
    ]);
  });

  it("writes the target as its short label, in capitals when it has no other", () => {
    renderList(
      "en",
      ["docx", "jpg", "parquet", "pptx", "xlsx", "plain-text", "xyz", ""].map((to, i) => row(String(i), "done", at(30), { to })),
    );
    expect(buttons().map((button) => button.querySelector(".runlist__to")?.textContent)).toEqual([
      "DOCX",
      "JPG",
      "Parquet",
      "PPTX",
      "XLSX",
      "Plain text",
      "XYZ",
      "",
    ]);
  });

  it("puts the mark between the name and the target", () => {
    renderList();
    expect([...buttons()[3].children].map((child) => child.className)).toEqual([
      "runlist__name",
      "icon icon--circle-x runlist__mark",
      "runlist__to",
      "visually-hidden",
    ]);
  });

  it("marks a run that stopped with failed files and says so", () => {
    renderList("en", [row("part", "stopped", at(30), { failures: true }), row("busy", "converting", at(30), { failures: true })]);
    expect(buttons().map((button) => button.querySelector(".runlist__mark") !== null)).toEqual([true, false]);
    expect(buttons()[0].querySelector(".visually-hidden")?.textContent).toBe("Stopped, some files failed");
    cleanup();
    renderList("ar", [row("part", "stopped", at(30), { failures: true })]);
    expect(buttons()[0].querySelector(".visually-hidden")?.textContent).toBe("توقّف، وفشل بعض الملفات");
  });

  it("shows the whole name and the state in a tooltip on hover and on keyboard focus, with no title", () => {
    const long = "Annual report of the northern district, second revision, final.csv";
    renderList("en", [row("a", "failed", at(30), { name: long }), row("b", "stopped", at(30), { failures: true })]);
    vi.useFakeTimers();
    const tip = () => document.querySelector(".tooltip")?.textContent ?? null;
    try {
      fireEvent.mouseEnter(buttons()[0]);
      act(() => void vi.advanceTimersByTime(300));
      expect(tip()).toBe(`${long} · Failed`);
      fireEvent.mouseLeave(buttons()[0]);
      act(() => void vi.advanceTimersByTime(300));
      expect(tip()).toBeNull();
      const second = buttons()[1];
      const matches = second.matches.bind(second);
      vi.spyOn(second, "matches").mockImplementation((selector) => selector === ":focus-visible" || matches(selector));
      act(() => second.focus());
      act(() => void vi.advanceTimersByTime(10));
      expect(tip()).toBe("b.csv · Stopped, some files failed");
      expect(document.querySelectorAll(".runlist [title]")).toHaveLength(0);
    } finally {
      vi.useRealTimers();
    }
  });

  it("tells assistive technology the keys that step through the list", () => {
    renderList();
    expect(screen.getByRole("navigation").getAttribute("aria-keyshortcuts")).toBe("Alt+ArrowUp Alt+ArrowDown");
    expect(screen.getByRole("navigation").hasAttribute("data-action")).toBe(false);
  });
});

describe("RunList selected row in view", () => {
  const VIEW = { top: 100, height: 200 };
  const PITCH = 34;
  const HEIGHT = 32;
  const many = (selected: number | null, over: Partial<RunRow> = {}) =>
    Array.from({ length: 33 }, (_, i) => row(`r${i}`, "done", at(30), i === selected ? { selected: true, ...over } : {}));
  let shown = true;
  let resized: (() => void) | null = null;
  const disconnect = vi.fn();

  beforeEach(() => {
    shown = true;
    resized = null;
    disconnect.mockClear();
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(callback: () => void) {
          resized = callback;
        }
        observe() {}
        disconnect = disconnect;
      },
    );
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      if (!shown) return new DOMRect();
      if (this.matches("nav")) return new DOMRect(0, VIEW.top, 240, VIEW.height);
      const list = this.closest("nav");
      const index = list ? [...list.querySelectorAll("[data-run]")].indexOf(this) : -1;
      return index < 0 ? new DOMRect() : new DOMRect(0, VIEW.top + index * PITCH - list!.scrollTop, 240, HEIGHT);
    });
  });

  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  const listOf = (rows: RunRow[], openId = rows.find((row) => row.selected)?.id ?? "none") => (
    <I18nContext.Provider value={makeTranslator("en")}>
      <button type="button">elsewhere</button>
      <RunList rows={rows} openId={openId} now={NOW} onSelect={() => {}} />
    </I18nContext.Provider>
  );
  const nav = () => screen.getByRole("navigation");
  const endOf = (index: number) => index * PITCH + HEIGHT - VIEW.height;

  it("shows the row selected when the list opens", () => {
    render(listOf(many(20)));
    expect(nav().scrollTop).toBe(endOf(20));
  });

  it("scrolls down and up by the least amount that shows the whole row, and keeps focus", () => {
    const { rerender } = render(listOf(many(0)));
    const elsewhere = screen.getByRole("button", { name: "elsewhere" });
    elsewhere.focus();
    rerender(listOf(many(20)));
    expect(nav().scrollTop).toBe(endOf(20));
    rerender(listOf(many(3)));
    expect(nav().scrollTop).toBe(3 * PITCH);
    expect(document.activeElement).toBe(elsewhere);
  });

  it("does not scroll when the row is already in view or none is selected", () => {
    const { rerender } = render(listOf(many(0)));
    nav().scrollTop = 40;
    rerender(listOf(many(4)));
    expect(nav().scrollTop).toBe(40);
    rerender(listOf(many(null)));
    expect(nav().scrollTop).toBe(40);
  });

  it("leaves a list scrolled by hand alone while the same conversion stays selected", () => {
    const { rerender } = render(listOf(many(0)));
    nav().scrollTop = 500;
    rerender(listOf(many(0, { status: "failed" })));
    rerender(listOf([row("new", "waiting", at(30, 14)), ...many(0)]));
    expect(nav().scrollTop).toBe(500);
  });

  it("leaves a list scrolled by hand alone while the open file is read again and its row is gone", () => {
    const { rerender } = render(listOf(many(0)));
    nav().scrollTop = 500;
    rerender(listOf(many(null), "r0"));
    rerender(listOf(many(0)));
    expect(nav().scrollTop).toBe(500);
    rerender(listOf(many(20)));
    rerender(listOf(many(0)));
    expect(nav().scrollTop).toBe(0);
  });

  it("shows the same row again when it is selected after a new conversion was open", () => {
    const { rerender } = render(listOf(many(0)));
    rerender(listOf(many(null), "new"));
    nav().scrollTop = 500;
    rerender(listOf(many(0)));
    expect(nav().scrollTop).toBe(0);
  });

  it("shows a row selected while the list was not drawn once it is drawn again", () => {
    const { rerender } = render(listOf(many(0)));
    shown = false;
    rerender(listOf(many(20)));
    resized?.();
    expect(nav().scrollTop).toBe(0);
    shown = true;
    resized?.();
    expect(nav().scrollTop).toBe(endOf(20));
    expect(disconnect).toHaveBeenCalledTimes(1);
  });

  it("shows the whole of a row that is cut off at either edge", () => {
    const { rerender } = render(listOf(many(0)));
    rerender(listOf(many(5)));
    expect(nav().scrollTop).toBe(endOf(5));
    rerender(listOf(many(20)));
    rerender(listOf(many(15)));
    expect(nav().scrollTop).toBe(15 * PITCH);
  });

  it("stops waiting for a list that closes before it is drawn again", () => {
    shown = false;
    const { unmount } = render(listOf(many(20)));
    unmount();
    expect(disconnect).toHaveBeenCalledTimes(1);
  });
});
