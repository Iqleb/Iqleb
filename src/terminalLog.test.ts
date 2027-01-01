import { describe, expect, it } from "vitest";
import { ONE_PDF } from "./components/plan/model";
import { commandArgs, commandText, type ConvertRequest } from "./commandLine";
import type { AppError, BatchFileOutcome, ConvertOutcome } from "./ipc.generated";
import { LOG_LIMIT, appendLines, type LogLine, type RunEvent } from "./terminalLog";
import { inspection } from "./testing/inspection";

const ids = () => {
  let id = 0;
  return () => (id += 1);
};

const run = (events: RunEvent[]) => {
  const next = ids();
  return events.reduce<LogLine[]>((lines, event) => appendLines(lines, event, next), []);
};

const outcome: ConvertOutcome = { rows: 3, inputBytes: 100, outputBytes: 40, outputPath: "/data/orders.parquet", durationMs: 120 };
const failure: AppError = { kind: "unsupported-input", message: "", fields: { name: "a.xyz" } };
const stop: AppError = { kind: "cancelled", message: "", fields: {} };
const request: ConvertRequest = { command: "convert_file", formats: ["csv"], args: { input: "/data/orders.csv", to: "parquet" } };
const planned = [{ path: "/data/orders.parquet", replaces: false, renamed: false }];

describe("the terminal log", () => {
  it("adds one opened line when a file is opened", () => {
    const lines = run([{ kind: "opened", path: "/data/orders.csv", info: inspection() }]);
    expect(lines).toHaveLength(1);
    expect(lines[0]).toMatchObject({ kind: "opened", name: "orders.csv" });
  });

  it("adds the command sent and one result line for a finished conversion", () => {
    const text = commandText(commandArgs(request, planned)!, "linux");
    const lines = run([
      { kind: "started", at: 1, text, sentence: "orders.csv → Parquet" },
      { kind: "converted", input: "/data/orders.csv", outcome, notices: [] },
    ]);
    expect(lines.map((line) => line.kind)).toEqual(["command", "result"]);
    expect(lines[0]).toMatchObject({ text: "iqleb convert /data/orders.csv --to parquet -o /data/orders.parquet" });
    expect(lines[1]).toMatchObject({ input: "orders.csv", output: "orders.parquet", outputPath: "/data/orders.parquet", bytes: 40, durationMs: 120, verified: false });
  });

  it("marks a result verified only when the outcome carries a passed verification", () => {
    const lines = run([{ kind: "converted", input: "/data/orders.csv", outcome: { ...outcome, verification: "values" }, notices: ["Dates became text"] }]);
    expect(lines[0]).toMatchObject({ kind: "result", verified: true });
    expect(lines[1]).toMatchObject({ kind: "notice", text: "Dates became text" });
  });

  it("adds a failed line and a stopped line", () => {
    const lines = run([
      { kind: "failed", input: "/data/a.xyz", error: failure },
      { kind: "failed", input: "/data/b.csv", error: stop },
    ]);
    expect(lines).toMatchObject([
      { kind: "failed", name: "a.xyz", error: failure },
      { kind: "stopped", name: "b.csv" },
    ]);
  });

  it("does not mark a result verified when the outcome's verification is null", () => {
    const lines = run([{ kind: "converted", input: "/data/orders.csv", outcome: { ...outcome, verification: null }, notices: [] }]);
    expect(lines[0]).toMatchObject({ kind: "result", verified: false });
  });

  it("adds no failure line for a skipped file that carries an error", () => {
    const results: BatchFileOutcome[] = [{ index: 0, input: "/in/c.csv", ok: false, skipped: true, error: failure }];
    expect(run([{ kind: "ran", name: "/in", results, durationMs: 1 }]).map((line) => line.kind)).toEqual(["summary"]);
  });

  it("counts the converted, skipped, failed and stopped files of one run", () => {
    const results: BatchFileOutcome[] = [
      { index: 0, input: "/in/a.csv", ok: true },
      { index: 1, input: "/in/b.csv", ok: false, error: failure },
      { index: 2, input: "/in/c.csv", ok: false, skipped: true },
      { index: 3, input: "/in/d.csv", ok: false, error: stop },
      { index: 4, input: "/in/e.csv", ok: false, error: stop },
    ];
    expect(run([{ kind: "ran", name: "/in", results, durationMs: 900 }])).toEqual([
      { id: 1, kind: "summary", name: "in", ok: 1, total: 5, skipped: 1, notStarted: 2, durationMs: 900 },
      { id: 2, kind: "failed", name: "b.csv", error: failure },
    ]);
  });

  it("names the one PDF of a folder run in words and keeps the folder's name", () => {
    const results: BatchFileOutcome[] = [
      { index: 0, input: "/in/a.csv", ok: true },
      { index: 0, input: ONE_PDF, ok: false, error: failure },
    ];
    expect(run([{ kind: "ran", name: "/in", results, durationMs: 1 }])).toMatchObject([
      { kind: "summary", name: "in" },
      { kind: "failed", name: { words: "planOnePdfPart" } },
    ]);
  });

  it("names a run without a folder as a selection, not after its first file or the one-PDF key", () => {
    const files: BatchFileOutcome[] = [
      { index: 0, input: "/in/a.csv", ok: true },
      { index: 1, input: "/in/b.csv", ok: false, error: stop },
    ];
    const one: BatchFileOutcome = { index: 0, input: ONE_PDF, ok: true };
    const selection = { words: "planSelection" };
    const lines = run([
      { kind: "ran", name: null, results: files, durationMs: 1 },
      { kind: "ran", name: null, results: [one], durationMs: 1 },
      { kind: "ran", name: null, results: [...files, one], durationMs: 1 },
      { kind: "failed", input: null, error: failure },
      { kind: "failed", input: null, error: stop },
    ]);
    expect(lines.map((line) => line.kind)).toEqual(["summary", "summary", "summary", "failed", "stopped"]);
    for (const line of lines) expect(line).toMatchObject({ name: selection });
    expect(JSON.stringify(lines)).not.toContain("one-pdf");
  });

  it("names a run of a whole drive after the drive", () => {
    expect(run([{ kind: "ran", name: "D:\\", results: [], durationMs: 1 }])).toMatchObject([{ kind: "summary", name: "D:\\" }]);
  });

  it(`keeps the last ${LOG_LIMIT} lines`, () => {
    const events = Array.from({ length: LOG_LIMIT + 1 }, (_, i): RunEvent => ({ kind: "failed", input: `/in/${i}.csv`, error: failure }));
    const lines = run(events);
    expect(lines).toHaveLength(LOG_LIMIT);
    expect(lines[0]).toMatchObject({ name: "1.csv" });
    expect(lines.at(-1)).toMatchObject({ name: `${LOG_LIMIT}.csv` });
  });
});
