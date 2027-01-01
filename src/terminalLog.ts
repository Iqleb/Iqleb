import { useCallback, useState } from "react";
import { ONE_PDF } from "./components/plan/model";
import { isCancellation, type TKey } from "./i18n";
import type { AppError, BatchFileOutcome, ConvertOutcome, DesktopInspection } from "./ipc.generated";
import { baseName } from "./state";

export const LOG_LIMIT = 200;

export type RunEvent =
  | { kind: "opened"; path: string; info: DesktopInspection }
  | { kind: "started"; at: number; text: string | null; sentence: string }
  | { kind: "converted"; input: string; outcome: ConvertOutcome; notices: readonly string[] }
  | { kind: "ran"; name: string | null; results: readonly BatchFileOutcome[]; lossy?: number; durationMs: number }
  | { kind: "failed"; input: string | null; error: AppError };

export type LogName = string | { words: TKey };

type LogEntry =
  | { kind: "opened"; name: string; info: DesktopInspection }
  | { kind: "command"; at: number; text: string | null; sentence: string }
  | { kind: "result"; input: string; output: string; outputPath: string; bytes: number; durationMs: number; verified: boolean }
  | { kind: "notice"; text: string }
  | { kind: "summary"; name: LogName; ok: number; total: number; lossy?: number; skipped: number; notStarted: number; durationMs: number }
  | { kind: "failed"; name: LogName; error: AppError }
  | { kind: "stopped"; name: LogName };

export type LogLine = LogEntry & { id: number };

const passed = (verification: unknown) => verification !== null && verification !== undefined;

const runName = (path: string | null): LogName => (path === null ? { words: "planSelection" } : baseName(path) || path);

const resultName = (input: string): LogName => (input === ONE_PDF ? { words: "planOnePdfPart" } : baseName(input));

const stopped = (result: BatchFileOutcome) => !result.ok && !result.skipped && !!result.error && isCancellation(result.error);

export function entriesFor(event: RunEvent): LogEntry[] {
  switch (event.kind) {
    case "opened":
      return [{ kind: "opened", name: baseName(event.path), info: event.info }];
    case "started":
      return [{ kind: "command", at: event.at, text: event.text, sentence: event.sentence }];
    case "converted": {
      const { outcome } = event;
      return [
        {
          kind: "result",
          input: baseName(event.input),
          output: baseName(outcome.outputPath),
          outputPath: outcome.outputPath,
          bytes: outcome.outputBytes,
          durationMs: outcome.durationMs,
          verified: passed(outcome.verification),
        },
        ...event.notices.map((text): LogEntry => ({ kind: "notice", text })),
      ];
    }
    case "ran": {
      const failed = event.results.filter((result) => !result.ok && !result.skipped && result.error && !stopped(result));
      return [
        {
          kind: "summary",
          name: runName(event.name),
          ok: event.results.filter((result) => result.ok).length,
          total: event.results.length,
          lossy: event.lossy,
          skipped: event.results.filter((result) => result.skipped).length,
          notStarted: event.results.filter(stopped).length,
          durationMs: event.durationMs,
        },
        ...failed.map((result): LogEntry => ({ kind: "failed", name: resultName(result.input), error: result.error! })),
      ];
    }
    case "failed":
      return [
        isCancellation(event.error)
          ? { kind: "stopped", name: runName(event.input) }
          : { kind: "failed", name: runName(event.input), error: event.error },
      ];
  }
}

export function appendLines(lines: readonly LogLine[], event: RunEvent, nextId: () => number): LogLine[] {
  const added = entriesFor(event).map((entry): LogLine => ({ ...entry, id: nextId() }));
  return [...lines, ...added].slice(-LOG_LIMIT);
}

let lineSequence = 0;
const nextLineId = () => (lineSequence += 1);

export function useTerminalLog() {
  const [lines, setLines] = useState<LogLine[]>([]);
  const add = useCallback((event: RunEvent) => setLines((current) => appendLines(current, event, nextLineId)), []);
  return { lines, add };
}
