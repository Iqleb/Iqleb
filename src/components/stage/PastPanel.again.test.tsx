import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (_command: string, args: { paths: string[] }) => Promise.resolve(args.paths.map(() => 5)),
}));

import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import type { HistoryEntry } from "../../ipc.generated";
import { KEYMAP } from "../../keymap";
import { PastPanel } from "./PastPanel";
import { historyEntry } from "../../testing/sessionFixtures";

afterEach(cleanup);

const entry = (overrides: Partial<HistoryEntry> = {}): HistoryEntry => historyEntry({
  id: "run-1",
  name: "book.xlsx",
  inputs: ["/d/book.xlsx"],
  outputs: ["/d/book.csv"],
  from: "xlsx",
  to: "csv",
  status: "stopped",
  startedAt: 1,
  finishedAt: 2,
  durationMs: 1,
  inputBytes: null,
  outputBytes: null,
  verification: "counts",
  ...overrides,
});

function show(past: HistoryEntry) {
  const onAgain = vi.fn();
  render(
    <I18nContext.Provider value={makeTranslator("en")}>
      <PastPanel entry={past} now={3} onReset={vi.fn()} onError={vi.fn()} onAgain={onAgain} />
    </I18nContext.Provider>,
  );
  return onAgain;
}

const bound = (button: HTMLElement) => [button.getAttribute("data-action"), button.getAttribute("aria-keyshortcuts")];

describe("convert a past row again", () => {
  it.each(["stopped", "failed"] as const)("is a bound control beside Start over on a %s row", (status) => {
    const onAgain = show(entry({ status }));
    const button = screen.getByRole("button", { name: "Convert again" });
    expect(bound(button)).toEqual(["convertAgain", KEYMAP.convertAgain]);
    expect(screen.getByRole("button", { name: "Start over" })).toBeTruthy();
    fireEvent.click(button);
    expect(onAgain).toHaveBeenCalledTimes(1);
  });

  it("is on the done face of a past row whose result is still there", async () => {
    const onAgain = show(entry({ status: "done" }));
    const button = await screen.findByRole("button", { name: "Convert again" });
    expect(bound(button)).toEqual(["convertAgain", KEYMAP.convertAgain]);
    fireEvent.click(button);
    expect(onAgain).toHaveBeenCalledTimes(1);
  });

  it("is absent for an entry of several files", () => {
    show(entry({ inputs: ["/d/a.xlsx", "/d/b.xlsx"], inputCount: 2, outputs: [], outputCount: 0 }));
    expect(screen.getByRole("button", { name: "Start over" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Convert again" })).toBeNull();
  });

  it.each(["sheets", "frames", "slides", "members", "combined"])("is absent for a %s run, which reruns as a different conversion", (mode) => {
    show(entry({ options: { mode }, outputs: [], outputCount: 0 }));
    expect(screen.getByRole("button", { name: "Start over" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Convert again" })).toBeNull();
  });
});
