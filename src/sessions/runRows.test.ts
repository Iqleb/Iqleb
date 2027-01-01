import { describe, expect, it } from "vitest";
import { backToChoose, openPlan, planItems } from "../components/plan/model";
import { makeTranslator } from "../i18n";
import type { DesktopInspection } from "../ipc.generated";
import type { Phase } from "../state";
import { newConversion, openConversion, pastConversion, patchConversion, startSessions, type Conversion } from "./conversions";
import { historyEntry } from "../testing/sessionFixtures";
import { dayLabel, daysAgo, groupByDay, hasMark, runRows, runStatusText, whenText } from "./runRows";

const at = (day: number, hour = 12, minute = 0) => new Date(2026, 10, day, hour, minute).getTime();
const NOW = at(30, 15);
const t = makeTranslator("en");
const info = { format: "csv" } as DesktopInspection;
const converting = {
  name: "converting",
  path: "/d/orders.csv",
  info,
  to: "parquet",
  rows: 0,
  percent: null,
  operationId: "gui-1",
  stage: null,
  completedPages: null,
  totalPages: null,
  cancelRequested: false,
} satisfies Phase;

describe("run rows", () => {
  it("counts calendar days, not elapsed hours", () => {
    expect(daysAgo(at(30, 0, 1), NOW)).toBe(0);
    expect(daysAgo(at(29, 23, 59), NOW)).toBe(1);
    expect(daysAgo(at(18), NOW)).toBe(12);
    expect(daysAgo(at(30, 23), NOW)).toBe(0);
  });

  it("groups rows under Today, Yesterday and a date", () => {
    const rows = runRows(
      [],
      "",
      [
        historyEntry({ id: "a", finishedAt: at(30, 14, 5) }),
        historyEntry({ id: "b", finishedAt: at(30, 9) }),
        historyEntry({ id: "c", finishedAt: at(29, 16, 48) }),
        historyEntry({ id: "d", finishedAt: at(18, 11, 2) }),
      ],
      "parquet",
    );
    const groups = groupByDay(rows, NOW);
    expect(groups.map((group) => [dayLabel(group, NOW, t), group.rows.map((row) => row.id)])).toEqual([
      ["Today", ["a", "b"]],
      ["Yesterday", ["c"]],
      ["18 Nov", ["d"]],
    ]);
  });

  it("writes the year on a date from another year", () => {
    const lastYear = new Date(2025, 11, 31, 10).getTime();
    expect(dayLabel({ daysAgo: daysAgo(lastYear, NOW), at: lastYear }, NOW, t)).toBe("31 Dec 2025");
  });

  it("says when a conversion finished", () => {
    expect(whenText(at(30, 14, 5), NOW, t)).toBe("Today 14:05");
    expect(whenText(at(29, 16, 48), NOW, t)).toBe("Yesterday 16:48");
    expect(whenText(at(18, 11, 2), NOW, t)).toBe("18 Nov 11:02");
    expect(whenText(at(29, 9, 7), NOW, makeTranslator("ar"))).toBe("أمس 09:07");
  });

  it("keeps a conversion whose new file is being checked among the converting ones", () => {
    const sessions = patchConversion(startSessions(newConversion("a", at(30, 10))), "a", { phase: { ...converting, stage: "checking" } });
    expect(runRows(sessions.conversions, "a", [], "json").map((row) => [row.status, row.to])).toEqual([["converting", "parquet"]]);
  });

  it("lists open conversions with their state and hides the history rows they cover", () => {
    let sessions = startSessions(newConversion("a", at(30, 10)));
    sessions = patchConversion(sessions, "a", { phase: { ...converting, percent: 0 } });
    sessions = openConversion(sessions, newConversion("b", at(30, 11)), "parquet");
    sessions = patchConversion(sessions, "b", { phase: { name: "ready", path: "/d/notes.csv", info, sheet: null } });
    const rows = runRows(
      sessions.conversions,
      sessions.selectedId,
      [historyEntry({ id: "gui-1", finishedAt: at(30, 10) }), historyEntry({ id: "old", name: "old.csv", status: "stopped", finishedAt: at(29) })],
      "json",
    );
    expect(rows.map((row) => [row.name, row.to, row.status, row.selected])).toEqual([
      ["notes.csv", "json", "waiting", true],
      ["orders.csv", "parquet", "converting", false],
      ["old.csv", "parquet", "stopped", false],
    ]);
    expect(rows[0].conversionId).toBe("b");
    expect(rows[2].entry?.id).toBe("old");
  });

  it("calls a run of a whole drive by the drive, as it is stored", () => {
    const phase = openPlan("D:\\", { root: "D:\\", files: [{ path: "D:\\a.csv", rel: "a.csv", bytes: 1, format: "csv", family: "tabular" }] }, {});
    const { conversions } = patchConversion(startSessions(newConversion("a", NOW)), "a", { phase });
    expect(runRows(conversions, "a", [], "").map((row) => row.name)).toEqual(["D:\\"]);
  });

  it("marks the history row whose past conversion is open and never lists an empty conversion", () => {
    const entry = historyEntry({ id: "old", status: "failed" });
    const sessions = openConversion(startSessions(newConversion("a", 1)), pastConversion("p", 2, entry));
    const rows = runRows(sessions.conversions, sessions.selectedId, [entry], "csv");
    expect(rows.map((row) => [row.id, row.status, row.selected])).toEqual([["old", "failed", true]]);
    expect(runRows(startSessions(newConversion("a", 1)).conversions, "a", [], "csv")).toEqual([]);
  });

  it.each([
    ["every sheet", { name: "sheets", sheets: ["S1", "S2"] }],
    ["every frame", { name: "frames", frames: ["1", "2"] }],
  ])("names a run of %s by the format it writes, whatever a preset chooses meanwhile", (_, flow) => {
    const phase = { ...flow, path: "/d/book.xlsx", info, to: "csv", saveTo: null, finished: false, results: [], operationId: "op-1", cancelRequested: false };
    const open = { ...newConversion("c1", NOW), phase } as Conversion;
    expect(runRows([open], "c1", [], "parquet")[0].to).toBe("csv");
  });

  it("names the format chosen now for a folder that is ready again after its run", () => {
    const ran = openPlan("/d", { root: "/d", files: [{ path: "/d/a.csv", rel: "a.csv", bytes: 1, format: "csv", family: "tabular" }] }, { csv: { to: "parquet", updatedAt: 1 } });
    const phase = { ...backToChoose({ ...ran, items: planItems(ran), started: true, finished: true }), kinds: { csv: "json" } };
    const { conversions } = patchConversion(startSessions(newConversion("a", NOW)), "a", { phase });
    expect(runRows(conversions, "a", [], "").map((row) => row.to)).toEqual(["json"]);
  });

  it("tells the folder of a file that stands in a folder of its own name", () => {
    const entry = historyEntry({ inputs: ["/data/orders.csv/2024/orders.csv"] });
    expect(runRows([], "", [entry], "")[0].folder).toBe("2024");
  });

  it("knows a stopped run that left failed files, stored or open", () => {
    const stored = runRows(
      [],
      "",
      [historyEntry({ id: "part", status: "stopped", failedCount: 2 }), historyEntry({ id: "plain", status: "stopped" })],
      "csv",
    );
    expect(stored.map((row) => [row.id, hasMark(row), runStatusText(row, t)])).toEqual([
      ["part", true, "Stopped, some files failed"],
      ["plain", false, "Stopped"],
    ]);
    const batch = (results: object[]) =>
      patchConversion(startSessions(newConversion("a", 1)), "a", {
        phase: { name: "plan", root: null, plan: { files: [] }, kinds: {}, files: {}, items: [], together: [], kept: [], started: true, finished: true, results } as never,
      });
    const failed = { input: "a", ok: false, error: { kind: "io" } };
    const cancelled = { input: "b", ok: false, error: { kind: "cancelled" } };
    const open = (results: object[]) => runRows(batch(results).conversions, "a", [], "csv")[0];
    expect([open([failed, cancelled]), open([cancelled])].map((row) => [row.status, hasMark(row)])).toEqual([
      ["stopped", true],
      ["stopped", false],
    ]);
    expect(hasMark({ status: "failed", failures: false })).toBe(true);
    expect(hasMark({ status: "converting", failures: true })).toBe(false);
  });
});
