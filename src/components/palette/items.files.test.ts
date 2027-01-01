import { describe, expect, it } from "vitest";
import { makeTranslator, type Lang } from "../../i18n";
import type { RunRow } from "../../sessions/runRows";
import { matchItems, paletteItems } from "./items";
import { paletteSource } from "../../testing/paletteSource";

const at = (day: number, hour: number, minute: number) => new Date(2026, 11, day, hour, minute).getTime();
const [open, close] = ["\u2068", "\u2069"];

const files = (row: Partial<RunRow>, lang: Lang = "en") =>
  paletteItems(makeTranslator(lang), paletteSource({
    rows: [{ id: "a", name: "Q3-review.pdf", to: "docx", status: "done", failures: false, at: at(21, 10, 21), folder: "Documents", selected: false, conversionId: null, entry: null, ...row }],
    now: at(21, 12, 0),
  })).filter((item) => item.group === "files");

describe("a file in the search", () => {
  it("shows its folder and its time, and no state when it is finished", () => {
    expect(files({})[0].hint).toBe(`${open}Documents${close} · Today 10:21`);
    expect(files({ at: at(20, 9, 30), folder: "Scans" })[0].hint).toBe(`${open}Scans${close} · Yesterday 09:30`);
    expect(files({}, "ar")[0].hint).toBe(`${open}Documents${close} · اليوم 10:21`);
  });

  it("shows the time alone when its folder is not known", () => {
    expect(files({ folder: undefined })[0].hint).toBe("Today 10:21");
  });

  it.each([
    [{ status: "failed" }, "Failed"],
    [{ status: "stopped" }, "Stopped"],
    [{ status: "converting" }, "Converting"],
    [{ status: "waiting" }, "Waiting"],
    [{ status: "failed", failures: true, partly: { done: 41, total: 42 } }, "41 of 42 converted"],
    [{ status: "done", failures: true, partly: { done: 41, total: 42 } }, "41 of 42 converted"],
  ] as const)("adds the state when it is not finished: %o", (row, state) => {
    expect(files(row)[0].hint).toBe(`${open}Documents${close} · Today 10:21 · ${state}`);
  });

  it("keeps a day that begins with a number after a folder in another script", () => {
    expect(files({ folder: "مستندات", at: at(3, 16, 5) })[0].hint).toBe(`${open}مستندات${close} · 3 Dec 16:05`);
  });

  it("is found by its folder and by its day", () => {
    const items = [...files({}), ...files({ id: "b", name: "scan.pdf", folder: "Scans", at: at(20, 9, 30) })];
    expect(matchItems(items, "pdf documents").map((item) => item.label)).toEqual(["Q3-review.pdf"]);
    expect(matchItems(items, "yesterday").map((item) => item.label)).toEqual(["scan.pdf"]);
  });
});
