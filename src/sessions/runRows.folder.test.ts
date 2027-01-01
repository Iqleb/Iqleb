import { describe, expect, it } from "vitest";
import { openPlan } from "../components/plan/model";
import type { DesktopInspection, HistoryEntry } from "../ipc.generated";
import type { Phase } from "../state";
import { historyEntry } from "../testing/sessionFixtures";
import { newConversion, patchConversion, startSessions } from "./conversions";
import { runRows } from "./runRows";

const stored = (over: Partial<HistoryEntry>) => runRows([], "", [historyEntry(over)], "")[0].folder;
const open = (phase: Phase) => runRows(patchConversion(startSessions(newConversion("a", 1)), "a", { phase }).conversions, "a", [], "")[0].folder;

describe("the folder a conversion was opened from", () => {
  it.each([
    ["a file on Windows", "Q3-review.pdf", ["C:\\Work\\Documents\\Q3-review.pdf"], "Documents"],
    ["a file on Linux", "scan-0412.pdf", ["/work/Scans/scan-0412.pdf"], "Scans"],
    ["a file at the top of a drive", "orders.csv", ["D:\\orders.csv"], "D:"],
    ["a folder, whose first file lies deeper", "shoot", ["/work/Pictures/shoot/day-1/a.png", "/work/Pictures/shoot/b.png"], "Pictures"],
    ["several files", "a.png", ["/work/Scans/a.png", "/work/Scans/b.png"], "Scans"],
  ])("is known for %s of an earlier session", (_what, name, inputs, folder) => {
    expect(stored({ name, inputs })).toBe(folder);
  });

  it("is known for a file and for a folder of this session", () => {
    expect(open({ name: "ready", path: "C:\\Work\\Documents\\orders.csv", info: { format: "csv" } as DesktopInspection, sheet: null })).toBe("Documents");
    const plan = openPlan("/work/Sales/2026", { root: "/work/Sales/2026", files: [{ path: "/work/Sales/2026/a.csv", rel: "a.csv", bytes: 1, format: "csv", family: "tabular" }] }, {});
    expect(open(plan)).toBe("Sales");
  });

  it("is left out when the entry does not hold it", () => {
    expect(stored({ name: "orders.csv", inputs: [] })).toBeFalsy();
    expect(stored({ name: "orders.csv", inputs: ["/orders.csv"] })).toBeFalsy();
  });
});
