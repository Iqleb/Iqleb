import type { AppError, BatchFileOutcome, HistoryEntry } from "./ipc.generated";
import { formatShortName } from "./formats";
import { errorTitle, type Translator } from "./i18n";
import { displayName } from "./names";
import { phaseName } from "./sessions/conversions";
import { shownName } from "./shownName";
import { baseName, durationText, type Phase } from "./state";

export type StatusWord = "ready" | "reading" | "converting" | "checking" | "done" | "stopped" | "failed";

export const outcomeOf = (done: number, total: number, failed: number) => ({
  failures: failed > 0,
  partly: done > 0 && failed > 0 ? { done, total } : undefined,
});

export const storedOutcome = ({ inputCount, outputCount, failedCount }: HistoryEntry) =>
  outcomeOf(Math.min(outputCount, inputCount - failedCount), inputCount, failedCount);

function queueStatus(finished: boolean, results: BatchFileOutcome[]): StatusWord {
  if (!finished) return "converting";
  if (results.some((result) => result.error?.kind === "cancelled")) return "stopped";
  return results.some((result) => !result.ok && !result.skipped) && !results.some((result) => result.ok) ? "failed" : "done";
}

export function statusWord(phase: Phase, error?: AppError | null): StatusWord {
  switch (phase.name) {
    case "inspecting":
      return "reading";
    case "unread":
      return error ? "failed" : "ready";
    case "ready":
      return phase.lastOutcome ?? "ready";
    case "converting":
      return phase.stage === "checking" ? "checking" : "converting";
    case "done":
      return "done";
    case "plan":
      return phase.started ? queueStatus(phase.finished, [...phase.kept, ...phase.results]) : "ready";
    case "sheets":
    case "frames":
      return queueStatus(phase.finished, phase.results);
    case "past":
      return phase.entry.status === "failed" && storedOutcome(phase.entry).partly ? "done" : phase.entry.status;
    default:
      return "ready";
  }
}

const NOT_ABOUT_OPENING = ["app-file-failed", "open-failed", "reveal-failed"];

export function refusedFile(error: AppError | null | undefined): string | null {
  const file = error?.kind === "unsupported-input" ? error.fields.name : error?.fields?.path;
  return file && !NOT_ABOUT_OPENING.includes(error!.kind) ? baseName(file) : null;
}

export function statusTitle(phase: Phase, t: Translator, target?: string, error?: AppError | null): string | null {
  if ((phase.name === "unread" || (phase.name === "ready" && phase.lastOutcome === "failed")) && error)
    return t("statusFailedNamed", {
      name: shownName(phase.path, t),
      reason: errorTitle(t, error.kind, error.fields),
    });
  if (phase.name === "converting" && phase.stage !== "checking" && target)
    return t("statusConvertingNamed", { name: shownName(phase.path, t), format: formatShortName(target, t) });
  if (phase.name === "done" && phase.elapsedMs !== undefined)
    return t("statusDoneNamed", { name: shownName(phase.path, t), time: durationText(phase.elapsedMs, t) });
  return null;
}

export function windowTitle(phase: Phase): string {
  const name = phase.name === "done" ? baseName(phase.outcome.outputPath) : phaseName(phase);
  return name ? `${displayName(name)} — Iqleb` : "Iqleb";
}
