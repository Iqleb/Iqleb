import { describe, expect, it } from "vitest";
import type { AppError } from "./ipc.generated";
import type { Phase } from "./state";
import { makeTranslator } from "./i18n";
import { refusedFile, statusTitle, statusWord, windowTitle } from "./status";

const phase = (value: object) => value as Phase;
const ok = { ok: true };
const failed = { ok: false, error: { kind: "io" } };
const cancelled = { ok: false, error: { kind: "cancelled" } };
const leftOut = { ok: false, skipped: true, error: { kind: "io" } };

describe("statusWord", () => {
  it.each([
    [{ name: "idle" }, "ready"],
    [{ name: "inspecting", path: "a.csv" }, "reading"],
    [{ name: "unread", path: "a.csv" }, "ready"],
    [{ name: "ready", path: "a.csv" }, "ready"],
    [{ name: "ready", path: "a.csv", lastOutcome: "stopped" }, "stopped"],
    [{ name: "ready", path: "a.csv", lastOutcome: "failed" }, "failed"],
    [{ name: "converting", path: "a.csv" }, "converting"],
    [{ name: "converting", path: "a.csv", stage: "checking" }, "checking"],
    [{ name: "done", outcome: { outputPath: "a.parquet" } }, "done"],
    [{ name: "plan", started: false, finished: false, results: [] }, "ready"],
    [{ name: "plan", started: true, finished: false, kept: [], results: [ok] }, "converting"],
    [{ name: "plan", started: true, finished: true, kept: [], results: [ok, failed] }, "done"],
    [{ name: "plan", started: true, finished: true, kept: [], results: [failed, failed] }, "failed"],
    [{ name: "plan", started: true, finished: true, kept: [], results: [ok, cancelled] }, "stopped"],
    [{ name: "plan", started: true, finished: true, kept: [ok], results: [failed] }, "done"],
    [{ name: "plan", started: true, finished: true, kept: [ok, cancelled], results: [ok] }, "stopped"],
    [{ name: "sheets", finished: false, results: [] }, "converting"],
    [{ name: "frames", finished: true, results: [ok] }, "done"],
    [{ name: "past", entry: { status: "done" } }, "done"],
    [{ name: "past", entry: { status: "failed" } }, "failed"],
    [{ name: "past", entry: { status: "failed", inputCount: 3, outputCount: 0, failedCount: 3 } }, "failed"],
    [{ name: "past", entry: { status: "failed", inputCount: 42, outputCount: 41, failedCount: 1 } }, "done"],
    [{ name: "past", entry: { status: "stopped" } }, "stopped"],
  ])("%j is %s", (value, word) => {
    expect(statusWord(phase(value))).toBe(word);
  });

  it.each([
    [{ name: "plan", started: true, finished: true, kept: [], results: [leftOut, leftOut] }, "done"],
    [{ name: "plan", started: true, finished: true, kept: [], results: [leftOut, failed] }, "failed"],
    [{ name: "sheets", finished: true, results: [leftOut] }, "done"],
    [{ name: "sheets", finished: true, results: [leftOut, failed] }, "failed"],
  ])("a file or sheet that was left out is no failure, as in a stored run: %j is %s", (value, word) => {
    expect(statusWord(phase(value))).toBe(word);
  });

  it("says failed for a file that could not be read while its failure is shown", () => {
    const unread = phase({ name: "unread", path: "/a/latin1.csv" });
    const error = { kind: "duplicate-column", message: "", fields: { name: "id" } } as AppError;
    expect(statusWord(unread, error)).toBe("failed");
    expect(statusTitle(unread, makeTranslator("en"), "parquet", error)).toContain("latin1.csv");
  });
});

describe("refusedFile", () => {
  const error = (kind: string, fields: Record<string, string>) => ({ kind, message: "", fields }) as AppError;

  it.each([
    [error("unsupported-input", { name: "notes.xyz" }), "notes.xyz"],
    [error("unsupported-input", { name: "C:\\data\\notes.xyz" }), "notes.xyz"],
    [error("document-refused", { path: "C:\\data\\budget.xlsx", code: "encrypted" }), "budget.xlsx"],
    [error("io", { path: "/home/a/orders.csv", detail: "denied" }), "orders.csv"],
  ])("names the file of %j", (refused, name) => {
    expect(refusedFile(refused)).toBe(name);
  });

  it.each([
    [error("app-file-failed", { path: "C:\\iqleb\\history.json" })],
    [error("open-failed", { path: "C:\\data\\orders.parquet" })],
    [error("reveal-failed", { path: "C:\\data\\orders.parquet" })],
    [error("duplicate-column", { name: "amount" })],
    [error("internal", { detail: "x" })],
    [null],
  ])("names no file for %j", (other) => {
    expect(refusedFile(other)).toBeNull();
  });
});

describe("windowTitle", () => {
  it("is the product name alone when no file is open", () => {
    expect(windowTitle(phase({ name: "idle" }))).toBe("Iqleb");
    expect(windowTitle(phase({ name: "plan", root: null, plan: { files: [] }, items: [], together: [], started: false, finished: false, results: [] }))).toBe("Iqleb");
  });

  it("puts the file name before the product name", () => {
    expect(windowTitle(phase({ name: "ready", path: "C:\\data\\orders.csv" }))).toBe("orders.csv — Iqleb");
    expect(windowTitle(phase({ name: "inspecting", path: "/home/a/notes.txt" }))).toBe("notes.txt — Iqleb");
    expect(windowTitle(phase({ name: "past", entry: { name: "orders.csv" } }))).toBe("orders.csv — Iqleb");
  });

  it("names the drive when the folder is a whole drive", () => {
    expect(windowTitle(phase({ name: "plan", root: "D:\\", plan: { files: [] }, started: false, finished: false, results: [] }))).toBe("D:\\ — Iqleb");
  });

  it("names the written file once a conversion is done", () => {
    const done = { name: "done", path: "/a/orders.csv", outcome: { outputPath: "/a/orders.parquet" } };
    expect(windowTitle(phase(done))).toBe("orders.parquet — Iqleb");
  });
});

describe("statusTitle", () => {
  const t = makeTranslator("en");

  it("names the file and the format while converting", () => {
    expect(statusTitle(phase({ name: "converting", path: "/a/orders.csv" }), t, "parquet")).toBe("Converting orders.csv to Parquet");
  });

  it("names the file and the time when done", () => {
    expect(statusTitle(phase({ name: "done", path: "/a/orders.csv", elapsedMs: 5000 }), t, "parquet")).toBe("Converted orders.csv in 5 seconds");
  });

  it("leaves every other state to its general sentence", () => {
    for (const value of [{ name: "idle" }, { name: "ready", path: "a.csv" }, { name: "done", path: "a.csv" }, { name: "converting", path: "a.csv" }]) {
      expect(statusTitle(phase(value), t, value.name === "converting" ? undefined : "csv")).toBeNull();
    }
  });

  it("does not say that a file is converted to a format while the new one is read back", () => {
    expect(statusTitle(phase({ name: "converting", path: "/a/orders.csv", stage: "checking" }), t, "parquet")).toBeNull();
  });
});
