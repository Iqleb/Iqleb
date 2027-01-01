import type { HistoryEntry } from "../ipc.generated";

export function historyEntry(over: Partial<HistoryEntry> = {}): HistoryEntry {
  return {
    id: "gui-1",
    name: "orders.csv",
    inputs: ["/data/orders.csv"],
    inputCount: 1,
    outputs: ["/data/out/orders.parquet"],
    outputCount: 1,
    failedCount: 0,
    from: "csv",
    to: "parquet",
    status: "done",
    startedAt: 0,
    finishedAt: 0,
    durationMs: 1200,
    inputBytes: 2048,
    outputBytes: 1024,
    error: null,
    options: {},
    verification: null,
    ...over,
  };
}
