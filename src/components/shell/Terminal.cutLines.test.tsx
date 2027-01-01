import { act, cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { errorTitle, makeTranslator, type Lang } from "../../i18n";
import type { LogLine } from "../../terminalLog";
import { inspection } from "../../testing/inspection";
import { Terminal } from "./Terminal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve() }));

const LONG = "quarterly-orders-for-the-northern-region";
const COMMAND = `iqleb convert /data/${LONG}.csv --to parquet`;
const error = { kind: "io", message: "", fields: {} };

const LINES: LogLine[] = [
  { id: 1, kind: "opened", name: `${LONG}.csv`, info: inspection() },
  { id: 2, kind: "command", at: 0, text: COMMAND, sentence: "Parquet" },
  { id: 3, kind: "result", input: `${LONG}.csv`, output: `${LONG}.parquet`, outputPath: "/data/out.parquet", bytes: 40, durationMs: 120, verified: true },
  { id: 4, kind: "opened", name: "a.csv", info: inspection() },
  { id: 5, kind: "command", at: 0, text: null, sentence: `Parquet · next to ${LONG}` },
  { id: 6, kind: "notice", text: `The dates in ${LONG} became text` },
  { id: 7, kind: "failed", name: `${LONG}.csv`, error },
];

const FULL = [
  `opened ${LONG}.csv · CSV · 0 columns`,
  COMMAND,
  `${LONG}.csv → ${LONG}.parquet · 40 B · under a second ✓`,
  null,
  `Parquet · next to ${LONG}`,
  `The dates in ${LONG} became text`,
  `${LONG}.csv: ${errorTitle(makeTranslator("en"), "io")}`,
];

let narrow: boolean;
let resized: () => void;

beforeEach(() => {
  vi.useFakeTimers();
  narrow = true;
  resized = () => undefined;
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(100);
  vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockImplementation(function (this: HTMLElement) {
    return narrow && this.closest(".ln")?.textContent?.includes(LONG) ? 150 : 100;
  });
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(callback: () => void) {
        resized = callback;
      }
      observe() {}
      disconnect() {}
    },
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

const terminal = (lines: readonly LogLine[], lang: Lang) => {
  const props = { onHide: vi.fn(), onError: vi.fn() };
  return (
    <I18nContext.Provider value={makeTranslator(lang)}>
      <Terminal lines={lines} {...props} />
    </I18nContext.Provider>
  );
};
const show = (lines: readonly LogLine[] = LINES, lang: Lang = "en") => render(terminal(lines, lang));
const drawn = () => [...document.querySelectorAll<HTMLElement>(".term .ln")];
const bubble = () => document.querySelector(".tooltip")?.textContent ?? null;
const read = () => bubble()?.replace(/[\u2066-\u2069]/g, "") ?? null;
const pass = (ms: number) => act(() => void vi.advanceTimersByTime(ms));

function hover(line: HTMLElement) {
  fireEvent.mouseEnter(line);
  pass(300);
  const shown = read();
  fireEvent.mouseLeave(line);
  pass(300);
  return shown;
}

function focusFromKeyboard(element: HTMLElement) {
  const matches = element.matches.bind(element);
  vi.spyOn(element, "matches").mockImplementation((selector) => selector === ":focus-visible" || matches(selector));
  act(() => element.focus());
  pass(10);
  return read();
}

describe("a terminal line too long for the island", () => {
  it("shows its whole text in the tooltip on hover, and a line that fits shows none", () => {
    show();
    expect(drawn().map(hover)).toEqual(FULL);
    expect(document.querySelectorAll(".term [title]")).toHaveLength(0);
  });

  it("shows its whole text while its own Copy or link has keyboard focus", () => {
    show();
    const [, command, result] = drawn();
    expect(focusFromKeyboard(command.querySelector("button")!)).toBe(FULL[1]);
    expect(focusFromKeyboard(result.querySelector("button")!)).toBe(FULL[2]);
    expect([command, result].map((line) => line.hasAttribute("tabindex"))).toEqual([false, false]);
  });

  it("is a tab stop when it holds no control, and the arrow keys move between those lines", () => {
    show();
    const lines = drawn();
    const stops = () => lines.map((line) => line.getAttribute("tabindex"));
    expect(stops()).toEqual(["0", null, null, null, "-1", "-1", "-1"]);
    expect(focusFromKeyboard(lines[0])).toBe(FULL[0]);
    const press = (key: string) => {
      fireEvent.keyDown(document.activeElement!, { key });
      return lines.indexOf(document.activeElement as HTMLElement);
    };
    expect(["ArrowUp", "ArrowDown", "ArrowDown", "End", "ArrowDown", "Home", "End"].map(press)).toEqual([0, 4, 5, 6, 6, 0, 6]);
    expect(stops()).toEqual(["-1", null, null, null, "-1", "-1", "0"]);
    expect(focusFromKeyboard(lines[6])).toBe(FULL[6]);
  });

  it("keeps the space between its parts, because a row drops text that is only a space", () => {
    show();
    const loose = drawn().flatMap((line) => [...line.childNodes]).filter((node) => node.nodeType === Node.TEXT_NODE);
    expect(loose).toEqual([]);
  });

  it("is laid out in parts only while it is too long, and keeps the focus on its link through the change", () => {
    const rows = () => drawn().map((line) => line.hasAttribute("data-cut"));
    show();
    expect(rows()).toEqual([true, true, true, false, true, true, true]);
    const link = document.querySelector<HTMLElement>(".term .res button")!;
    act(() => link.focus());
    narrow = false;
    act(() => resized());
    expect(rows()).toEqual([false, false, false, false, false, false, false]);
    expect(document.activeElement).toBe(link);
  });

  it("is measured again when the island changes its width and when a line is added", () => {
    narrow = false;
    const { rerender } = show(LINES.slice(0, 1));
    expect(hover(drawn()[0])).toBeNull();
    expect(drawn()[0].hasAttribute("tabindex")).toBe(false);
    narrow = true;
    act(() => resized());
    expect(hover(drawn()[0])).toBe(FULL[0]);
    rerender(terminal(LINES.slice(0, 2), "en"));
    expect(hover(drawn()[1])).toBe(FULL[1]);
    narrow = false;
    act(() => resized());
    expect(drawn().map(hover)).toEqual([null, null]);
  });

  it("keeps the line's left-to-right order inside an Arabic tooltip", () => {
    show(LINES.slice(1, 3), "ar");
    const [command, result] = drawn();
    fireEvent.mouseEnter(command);
    pass(300);
    expect(bubble()).toBe(`\u2066\u2066${COMMAND}\u2069\u2069`);
    fireEvent.mouseLeave(command);
    pass(300);
    fireEvent.mouseEnter(result);
    pass(300);
    expect(bubble()).toBe(
      `\u2066\u2068${LONG}.csv\u2069 → \u2068${LONG}.parquet\u2069 · \u2067\u206640 B\u2069\u2069 · \u2067أقل من ثانية\u2069 ✓\u2069`,
    );
  });
});
