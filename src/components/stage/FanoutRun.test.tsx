import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { FanoutRun, type FanoutPhase } from "./FanoutRun";
import { COMMAND_OPEN_OUTPUT_PATH, COMMAND_REVEAL_OUTPUT_PATH, type BatchFileOutcome } from "../../ipc.generated";
import { GUARD_MS } from "../../motion";
import { folderOf } from "../../paths";
import { inspection } from "../../testing/inspection";

beforeEach(() => {
  mocks.invoke.mockReset().mockResolvedValue(null);
});
afterEach(cleanup);

const noop = () => {};
const RUN = { to: "csv", saveTo: null, finished: false, results: [], operationId: "op-1", cancelRequested: false };
const sheets = (over: object = {}): FanoutPhase => ({
  ...RUN,
  name: "sheets",
  path: "/d/book.xlsx",
  info: inspection({ format: "xlsx", sheetNames: ["S1", "S2"], fileBytes: 2048 }),
  sheets: ["S1", "S2"],
  ...over,
});
const frames = (over: object = {}): FanoutPhase => ({
  ...RUN,
  name: "frames",
  path: "/d/scan.gif",
  info: inspection({ format: "gif", family: "image" }),
  frames: ["1", "2"],
  ...over,
});
const done = (index: number, input: string, over: Partial<BatchFileOutcome> = {}): BatchFileOutcome => ({
  index,
  input,
  ok: true,
  outputPath: `/d/out-${input}.csv`,
  ...over,
});
const failed = (index: number, input: string): BatchFileOutcome => ({
  index,
  input,
  ok: false,
  error: { kind: "read-failed", message: "boom", fields: {} },
});
const cancelled = (index: number, input: string): BatchFileOutcome => ({
  index,
  input,
  ok: false,
  error: { kind: "cancelled", message: "cancelled", fields: { stage: "queue" } },
});
const blank = (index: number, input: string): BatchFileOutcome => ({
  index,
  input,
  ok: false,
  skipped: true,
  error: { kind: "empty-input", message: `Sheet '${input}' is empty`, fields: { detailTag: "sheet-is-empty", sheet: input } },
});

function show(phase: FanoutPhase, over: Partial<Parameters<typeof FanoutRun>[0]> = {}) {
  return render(<FanoutRun phase={phase} onCancel={noop} onReset={noop} onError={noop} {...over} />);
}
const bodyRows = () => [...document.querySelectorAll<HTMLElement>("tbody tr")];
const face = () => document.querySelector(".panel > .bar")?.getAttribute("data-face");
const proof = () => [...document.querySelectorAll(".bar__proof > span")].map((part) => part.textContent);

describe("a run in progress", () => {
  it.each([
    ["sheets", sheets(), ["S1", "S2"]],
    ["frames", frames(), ["1", "2"]],
  ] as const)("lists every one of the %s as in progress above the converting face", (_what, phase, names) => {
    show(phase);
    expect(bodyRows().map((row) => row.querySelector("th")!.textContent)).toEqual(names);
    expect(bodyRows().map((row) => row.querySelector("td")!.textContent)).toEqual(["In progress", "In progress"]);
    expect(face()).toBe("converting");
    expect(screen.getByText("Converting…")).toBeTruthy();
    expect(within(document.querySelector<HTMLElement>(".panel")!).getAllByRole("button").map((b) => b.getAttribute("aria-label") ?? b.textContent)).toEqual([
      "More",
      "Cancel",
    ]);
  });

  it("measures the rows that have ended and gives them their actions at once", () => {
    show(sheets({ results: [done(0, "S1")] }));
    expect(screen.getByRole("progressbar", { name: "Converting book.xlsx" }).getAttribute("aria-valuenow")).toBe("50");
    expect(screen.getByText("1 of 2 processed")).toBeTruthy();
    expect(within(bodyRows()[0]).getByRole("button", { name: "Open S1" })).toBeTruthy();
    expect(within(bodyRows()[1]).queryByRole("button")).toBeNull();
  });

  it("shows an open bar while the number of results is not known", () => {
    show(sheets({ sheets: [], results: [] }));
    expect(screen.getByRole("progressbar").hasAttribute("aria-valuenow")).toBe(false);
  });

  it("counts a failed and a skipped row as processed", () => {
    show(sheets({ sheets: ["S1", "S2", "S3", "S4"], results: [failed(0, "S1"), blank(1, "S2")] }));
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("50");
    expect(screen.getByText("2 of 4 processed")).toBeTruthy();
  });

  it("takes the actions away from a row whose output the run removed again", () => {
    const { rerender } = show(frames({ results: [done(0, "1")] }));
    expect(within(bodyRows()[0]).getAllByRole("button")).toHaveLength(2);
    rerender(<FanoutRun phase={frames({ finished: true, results: [failed(0, "1"), failed(1, "2")] })} onCancel={noop} onReset={noop} onError={noop} />);
    expect(within(bodyRows()[0]).queryByRole("button")).toBeNull();
    expect(within(bodyRows()[0]).getByText("boom")).toBeTruthy();
  });

  it("reports Cancel once and then says Cancelling…", () => {
    const onCancel = vi.fn();
    const { rerender } = show(sheets(), { onCancel });
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onCancel).toHaveBeenCalledTimes(1);
    rerender(<FanoutRun phase={sheets({ cancelRequested: true })} onCancel={onCancel} onReset={noop} onError={noop} />);
    const button = screen.getByRole("button", { name: "Cancelling…" });
    expect(button.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(button);
    expect(onCancel).toHaveBeenCalledTimes(1);
  });
});

describe("a finished run", () => {
  it("shows the done face with the count, the folder and Convert another", () => {
    const onReset = vi.fn();
    show(sheets({ finished: true, results: [done(0, "S1", { outputBytes: 512 }), done(1, "S2")] }), { onReset });
    expect(face()).toBe("done");
    expect(document.querySelector(".bar__state")!.textContent).toBe("2 of 2 sheets converted");
    expect(document.querySelector(".bar__path")!.textContent).toBe("/d");
    expect(proof()).toEqual(["2 files written", "the original is unchanged"]);
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(bodyRows()[0].querySelector(".plan__path")!.textContent).toBe("out-S1.csv");
    expect(within(bodyRows()[0]).getByText("512 B")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Convert another" }));
    expect(onReset).toHaveBeenCalledOnce();
  });

  it("names the whole folder on each Show in folder button, for the pointer and for a screen reader", () => {
    const outputPath = "/d/a folder with a long name/another folder with a long name/S1.csv";
    show(sheets({ finished: true, results: [done(0, "S1", { outputPath }), done(1, "S2")] }));
    const reveal = screen.getByRole("button", { name: "Show in folder S1" });
    expect(document.querySelector(".bar__path")!.textContent).not.toBe(folderOf(outputPath));
    expect(reveal.getAttribute("aria-description")).toContain(folderOf(outputPath));
    expect(reveal.parentElement!.className).toBe("tooltip-anchor");
  });

  it("says how many older files the run replaced, and nothing when it replaced none", () => {
    const replaced = { replaced: true } as Partial<BatchFileOutcome>;
    show(sheets({ finished: true, results: [done(0, "S1", replaced), done(1, "S2", replaced)] }));
    expect(proof()).toEqual(["2 files written", "2 older files replaced", "the original is unchanged"]);
    cleanup();
    show(frames({ finished: true, results: [done(0, "1", replaced), done(1, "2")] }));
    expect(proof()).toEqual(["2 files written", "1 older file replaced", "the original is unchanged"]);
    cleanup();
    show(sheets({ finished: true, results: [done(0, "S1"), done(1, "S2")] }));
    expect(proof()).toEqual(["2 files written", "the original is unchanged"]);
  });

  it("counts a failure on the done face and explains it in its row", () => {
    show(frames({ finished: true, results: [done(0, "1"), failed(1, "2")] }));
    expect(face()).toBe("done");
    expect(document.querySelector(".bar__mark")!.getAttribute("data-tone")).toBe("warning");
    expect(document.querySelector(".bar__state")!.textContent).toBe("1 of 2 frames converted");
    expect(proof()).toEqual(["1 file written", "1 failed", "the original is unchanged"]);
    expect(within(bodyRows()[1]).getByText("boom")).toBeTruthy();
    expect(within(bodyRows()[1]).queryByRole("button")).toBeNull();
  });

  it("shows the failed face when nothing was written", () => {
    show(sheets({ finished: true, results: [failed(0, "S1"), failed(1, "S2")] }));
    expect(face()).toBe("failed");
    expect(document.querySelector(".bar__res")).toBeNull();
    expect(proof()).toEqual(["2 failed", "the original is unchanged"]);
  });

  it("shows the stopped face, keeps the finished output and never calls a cancelled row failed", () => {
    show(sheets({ finished: true, results: [done(0, "S1"), cancelled(1, "S2")] }));
    expect(face()).toBe("stopped");
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
    expect(within(bodyRows()[1]).getByText("Not converted")).toBeTruthy();
    expect(proof()).toEqual(["Stopped", "1 file written", "1 not converted", "the original is unchanged"]);
    expect(screen.getAllByRole("button", { name: /^Open (?!with)/ })).toHaveLength(1);
    expect(screen.queryByText(/failed/)).toBeNull();
  });

  it("lists blank sheets as skipped with their reason, not as failed", () => {
    show(sheets({ finished: true, results: [done(0, "S1"), blank(1, "S2"), blank(2, "S3")] }));
    expect(face()).toBe("done");
    expect(document.querySelector(".bar__mark")!.getAttribute("data-tone")).toBeNull();
    expect(screen.getAllByText("Skipped")).toHaveLength(2);
    expect(bodyRows()[1].querySelector(".plan__why")!.textContent).toContain("S2");
    expect(proof()).toEqual(["1 file written", "2 skipped", "the original is unchanged"]);
  });

  it("leaves a blank sheet out of its total, as the list does, unless every sheet is blank", () => {
    show(sheets({ finished: true, results: [done(0, "S1"), failed(1, "S2"), blank(2, "S3")] }));
    expect(document.querySelector(".bar__state")!.textContent).toBe("1 of 2 sheets converted");
    cleanup();
    show(sheets({ finished: true, results: [blank(0, "S1"), blank(1, "S2")] }));
    expect(document.querySelector(".bar__state")!.textContent).toBe("0 of 2 sheets converted");
  });
});

describe("the check on a finished run", () => {
  const checked = (index: number, input: string) => done(index, input, { verification: "counts" });
  const READ_BACK = "every result checked by reading it back";

  it.each([
    ["sheets", sheets({ finished: true, results: [checked(0, "S1"), checked(1, "S2")] })],
    ["frames", frames({ finished: true, results: [checked(0, "1"), checked(1, "2")] })],
    ["slides", frames({ finished: true, slides: true, results: [checked(0, "1"), checked(1, "2")] })],
    ["fonts", frames({ finished: true, members: true, results: [checked(0, "1"), checked(1, "2")] })],
  ])("says every result of the %s was read back", (_, phase) => {
    show(phase);
    expect(proof()).toEqual(["2 files written", "the original is unchanged", READ_BACK]);
  });

  it("asks only the written results, so a failed row does not hide it", () => {
    show(sheets({ finished: true, results: [checked(0, "S1"), failed(1, "S2")] }));
    expect(proof()).toEqual(["1 file written", "1 failed", "the original is unchanged", READ_BACK]);
  });

  it("is left out when one written result was not checked", () => {
    show(sheets({ finished: true, results: [checked(0, "S1"), done(1, "S2")] }));
    expect(proof()).toEqual(["2 files written", "the original is unchanged"]);
  });
});

describe("Convert another in the place of Cancel", () => {
  it("ignores a late pointer click, then acts, and acts at once from the keyboard", () => {
    vi.useFakeTimers();
    try {
      const onReset = vi.fn();
      show(sheets({ finished: true, results: [done(0, "S1"), done(1, "S2")] }), { onReset });
      const another = screen.getByRole("button", { name: "Convert another" });
      fireEvent.click(another, { detail: 1 });
      expect(onReset).not.toHaveBeenCalled();
      fireEvent.click(another, { detail: 0 });
      expect(onReset).toHaveBeenCalledTimes(1);
      vi.advanceTimersByTime(GUARD_MS);
      fireEvent.click(another, { detail: 1 });
      expect(onReset).toHaveBeenCalledTimes(2);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("the words of each run", () => {
  it.each([
    ["a workbook", sheets(), "Sheet", "sheets", "One file per sheet, written next to the workbook"],
    ["a database", sheets({ info: inspection({ format: "sqlite" }) }), "Table", "tables", "One file per table, written next to the database"],
    ["an image", frames(), "Frame", "frames", "One file per frame, written next to the image"],
    ["a deck", frames({ slides: true }), "Slide", "slides", "One image per slide, written next to the deck"],
    ["a font collection", frames({ members: true }), "Font", "fonts", "One font per member, written next to the collection"],
  ] as const)("names what %s holds", (_what, phase, column, noun, placed) => {
    show({ ...phase, finished: true, results: [done(0, "a"), done(1, "b")] });
    expect(document.querySelector("thead th")!.textContent).toBe(column);
    expect(screen.getByText(`2 of 2 ${noun} converted`)).toBeTruthy();
    expect(screen.getByText(placed)).toBeTruthy();
  });

  it("does not say the results are next to the source when they are saved elsewhere", () => {
    const placed = "One file per sheet, written next to the workbook";
    show(sheets({ saveTo: "/exports" }));
    expect(screen.queryByText(placed)).toBeNull();
    cleanup();
    show(sheets({ finished: true, results: [done(0, "S1", { outputPath: "/exports/S1.csv" })] }));
    expect(screen.queryByText(placed)).toBeNull();
    expect(document.querySelector(".bar__path")!.textContent).toBe("/exports");
  });

  it.each([
    ["failed", failed],
    ["was cancelled", cancelled],
    ["was skipped", blank],
  ] as const)("does not say where the results are when every row %s", (_what, outcome) => {
    show(sheets({ finished: true, results: [outcome(0, "S1"), outcome(1, "S2")] }));
    expect(screen.queryByText("One file per sheet, written next to the workbook")).toBeNull();
  });
});

describe("a row's actions", () => {
  it("stay together when the row wraps", () => {
    show(sheets({ finished: true, results: [done(0, "S1"), done(1, "S2")] }));
    const together = document.querySelector(".plan__result > .plan__acts")!;
    expect(within(together as HTMLElement).getAllByRole("button").map((button) => button.textContent)).toEqual(["Open", "Show in folder"]);
  });

  it.each([
    ["Open", COMMAND_OPEN_OUTPUT_PATH],
    ["Show in folder", COMMAND_REVEAL_OUTPUT_PATH],
  ])("%s names its row, acts on its output and reports a refusal", async (action, command) => {
    const refusal = { kind: "internal", message: "no program opens this file", fields: {} };
    mocks.invoke.mockRejectedValue(refusal);
    const onError = vi.fn();
    show(sheets({ finished: true, results: [done(0, "S1"), done(1, "S2")] }), { onError });
    fireEvent.click(screen.getByRole("button", { name: `${action} S2` }));
    expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith(command, { path: "/d/out-S2.csv" });
    await waitFor(() => expect(onError).toHaveBeenCalledExactlyOnceWith(refusal));
  });
});

describe("what a row's conversion found", () => {
  it("lists findings, notes and pages in the row without a box", () => {
    const note = "Flattened transparency onto a white background.";
    show(
      frames({
        finished: true,
        results: [
          done(0, "1", { notes: [note], document: { pages: 3, diagnostics: [] } as never }),
          done(1, "2", { noteDetails: [{ kind: "typeRecovery", key: null, columns: ["city"], count: 1 }] as never }),
        ],
      }),
    );
    expect(within(bodyRows()[0]).getByText(note)).toBeTruthy();
    expect(within(bodyRows()[0]).getByText("3 pages")).toBeTruthy();
    expect(within(bodyRows()[1]).getByText("1 column was read as text")).toBeTruthy();
    expect(within(bodyRows()[1]).getByText("city")).toBeTruthy();
    expect(document.querySelector(".notice, .notices")).toBeNull();
  });

  it("says what a row lost before anything else about it", () => {
    const noteDetails = [
      { kind: "typeRecovery", key: null, columns: ["city"], count: 1 },
      { kind: "integerPrecision", key: null, columns: ["id"], count: 3 },
    ] as never;
    show(sheets({ finished: true, results: [done(0, "S1", { noteDetails }), done(1, "S2")] }));
    expect([...bodyRows()[0].querySelectorAll(".npop__list > li")].map((line) => line.getAttribute("data-tone"))).toEqual(["loss", "note"]);
  });
});

describe("a long run", () => {
  const names = Array.from({ length: 5000 }, (_, index) => String(index + 1));
  const rowAt = (index: number) => document.querySelector(`tr[aria-rowindex="${index + 2}"]`);

  it("renders only the rows in view, says how many there are and keeps the last action reachable", () => {
    show(frames({ frames: names, finished: true, results: names.map((name, index) => done(index, name)) }));
    expect(screen.getByRole("table").getAttribute("aria-rowcount")).toBe("5001");
    expect(bodyRows().length).toBeLessThan(200);
    expect(rowAt(0)).not.toBeNull();
    expect(rowAt(2500)).toBeNull();
    expect(rowAt(4999)).not.toBeNull();
    const gap = document.querySelector<HTMLElement>(".fanout__gap")!;
    expect(gap.getAttribute("aria-hidden")).toBe("true");
    expect(parseFloat(gap.querySelector("td")!.style.blockSize)).toBeGreaterThan(0);
  });

  it("renders the neighbours of the row that holds focus", () => {
    show(frames({ frames: names, finished: true, results: names.map((name, index) => done(index, name)) }));
    expect(rowAt(4998)).toBeNull();
    fireEvent.focus(within(rowAt(4999) as HTMLElement).getByRole("button", { name: "Open 5000" }));
    expect(rowAt(4998)).not.toBeNull();
  });

  it("renders every row of a short run without row numbers for assistive technology", () => {
    show(sheets());
    expect(screen.getByRole("table").hasAttribute("aria-rowcount")).toBe(false);
    expect(bodyRows()[0].hasAttribute("aria-rowindex")).toBe(false);
  });
});
