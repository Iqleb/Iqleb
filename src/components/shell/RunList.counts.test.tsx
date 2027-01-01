import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));

import { planItems, type PlanPhase } from "../plan/model";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import type { BatchFileOutcome, HistoryEntry } from "../../ipc.generated";
import { newConversion, patchConversion, startSessions } from "../../sessions/conversions";
import { runRows, type RunRow } from "../../sessions/runRows";
import type { Phase } from "../../state";
import { cancelled, ok, ready, running } from "../../testing/folderPlan";
import { inspection } from "../../testing/inspection";
import { CHECKS, CODES } from "../../testing/locales";
import { historyEntry } from "../../testing/sessionFixtures";
import { RunList } from "./RunList";

afterEach(cleanup);

const failing = (input: string): BatchFileOutcome => ({ index: 0, input, ok: false, error: { kind: "invalid-data", message: "", fields: {} } });
const leftOut = (input: string): BatchFileOutcome => ({ ...failing(input), skipped: true });
const stored = (over: Partial<HistoryEntry>) => runRows([], "", [historyEntry({ name: "shoot", ...over })], "csv");
const open = (phase: Phase) => runRows(patchConversion(startSessions(newConversion("a", 1)), "a", { phase }).conversions, "", [], "csv");
const inputs = planItems(ready()).map((item) => item.input);
const plan = (results: BatchFileOutcome[], kept: BatchFileOutcome[] = [], finished = true): PlanPhase => ({ ...running(ready(), results, finished), kept });
const sheets = (results: BatchFileOutcome[]): Phase => ({
  name: "sheets",
  to: "csv",
  path: "/d/book.xlsx",
  info: inspection({ format: "xlsx", sheetNames: ["S1", "S2", "S3"] }),
  sheets: ["S1", "S2", "S3"],
  saveTo: null,
  finished: true,
  results,
  operationId: "op",
  cancelRequested: false,
});

function shown(rows: RunRow[], lang: Lang = "en") {
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <RunList rows={rows} openId="new" now={0} onSelect={vi.fn()} />
    </I18nContext.Provider>,
  );
  const row = document.querySelector<HTMLElement>("[data-run]")!;
  const said = row.querySelector(".visually-hidden")!.textContent;
  return [said, row.querySelector(".runlist__mark")?.className.match(/icon--(\S+)/)![1]];
}

describe("the state of a run with failed files", () => {
  it.each([
    ["stored with 1 of 42 failed", stored({ status: "failed", inputCount: 42, outputCount: 41, failedCount: 1 }), "41 of 42 converted", "warning"],
    ["stored with a failed file kept after its check", stored({ status: "failed", inputCount: 5, outputCount: 5, failedCount: 1 }), "4 of 5 converted", "warning"],
    ["stored with every file failed", stored({ status: "failed", inputCount: 3, outputCount: 0, outputs: [], failedCount: 3 }), "Failed", "circle-x"],
    ["stored by an older version, without the count", stored({ status: "failed", inputCount: 3, outputCount: 2, failedCount: 0 }), "Failed", "circle-x"],
    ["stored after a stop", stored({ status: "stopped", inputCount: 5, outputCount: 2, failedCount: 1 }), "Stopped, some files failed · 2 of 5 converted", "warning"],
    ["stored after a stop that wrote nothing", stored({ status: "stopped", inputCount: 5, outputCount: 0, outputs: [], failedCount: 1 }), "Stopped, some files failed", "circle-x"],
    ["stored without a failure", stored({ inputCount: 42, outputCount: 42 }), "Done", undefined],
    ["open with 1 of 5 failed", open(plan([failing(inputs[0]), ...inputs.slice(1).map((input) => ok(input))])), "4 of 5 converted", "warning"],
    ["open with the same file failing again", open(plan([failing(inputs[0])], inputs.slice(1).map((input) => ok(input)))), "4 of 5 converted", "warning"],
    ["open with every file failed", open(plan(inputs.map(failing))), "Failed", "circle-x"],
    ["open after a stop", open(plan([ok(inputs[0]), failing(inputs[1]), ...inputs.slice(2).map(cancelled)])), "Stopped, some files failed · 1 of 5 converted", "warning"],
    ["open and still converting", open(plan([ok(inputs[0]), failing(inputs[1])], [], false)), "Converting", undefined],
    ["of every sheet, one failed", open(sheets([ok("S1"), failing("S2"), ok("S3")])), "2 of 3 converted", "warning"],
    ["of every sheet, one blank and left out", open(sheets([ok("S1"), { ...failing("S2"), skipped: true }, ok("S3")])), "Done", undefined],
  ])("%s", (_, rows, said, mark) => {
    expect(shown(rows)).toEqual([said, mark]);
  });

  it.each([
    ["a folder with every file left out", open(plan(inputs.map(leftOut))), "Done", undefined],
    ["a folder with one file failed and one left out", open(plan([failing(inputs[0]), leftOut(inputs[1]), ...inputs.slice(2).map((input) => ok(input))])), "3 of 4 converted", "warning"],
    ["every sheet with one failed and one left out", open(sheets([ok("S1"), failing("S2"), leftOut("S3")])), "1 of 2 converted", "warning"],
  ])("does not count what was left out of %s", (_, rows, said, mark) => {
    expect(shown(rows)).toEqual([said, mark]);
  });

  it("is written in every language", () => {
    for (const code of CODES) {
      const [text] = shown(stored({ status: "failed", inputCount: 42, outputCount: 41, failedCount: 1 }), code);
      expect(text).toBe(CHECKS[code].says.converted);
      cleanup();
    }
  });
});
