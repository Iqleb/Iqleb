import { failed, fileCount, leftOut, readyRun, tally, toSend, type PlanPhase } from "./components/plan/model";
import { planChanges } from "./components/plan/planChanges";
import { fanoutTitle } from "./components/stage/FanoutRun";
import { formatShortName } from "./formats";
import type { Translator } from "./i18n";
import { displayName } from "./names";
import { phaseName, phasePath } from "./sessions/conversions";
import { runFormat, runStatusText, type RunRow } from "./sessions/runRows";
import { shownName } from "./shownName";
import { formatBytes, isBusy, type Phase } from "./state";

function subject(phase: Phase, t: Translator): string {
  if (phase.name === "plan" && phase.root === null) return t("planFiles", { count: phase.plan.files.length });
  return displayName(phaseName(phase));
}

export function planEnding(phase: PlanPhase, t: Translator): string {
  const sum = tally(phase);
  if (sum.total === 0) return t("planNothing");
  const stopped = sum.notStarted > 0;
  return t(stopped ? "planStopped" : "planConverted", { count: sum.total, done: stopped ? sum.processed : sum.written, total: sum.total });
}

function planOpened(phase: PlanPhase, t: Translator): string {
  const files = phase.plan.files.length;
  if (files === 0) return t("saidNoFiles");
  const run = readyRun(phase);
  const facts = {
    files: t("planFiles", { count: files }),
    size: formatBytes(phase.plan.files.reduce((total, file) => total + file.bytes, 0), t.lang),
    convert: t("planToConvert", { count: fileCount(phase, toSend(run)) }),
    skipped: t("planSkipped", { count: leftOut(phase, run.items) }),
  };
  return phase.root === null ? t("saidOpenedSelection", facts) : t("saidOpened", { name: subject(phase, t), ...facts });
}

function fileAlone(phase: Phase): string | null {
  const several = phase.name === "plan" || (phase.name === "past" && phase.entry.inputs.length > 1);
  return several || phase.name === "unread" ? null : phasePath(phase);
}

export function fileSaid(read: string | null, before: Phase, after: Phase, t: Translator): string | null {
  const path = fileAlone(after);
  if (path === fileAlone(before)) return null;
  return after.name === "ready" && path === read ? t("saidOpenedFile", { name: subject(after, t) }) : "";
}

export function runSaid(row: RunRow, t: Translator): string {
  const format = runFormat(row, t);
  return [shownName(row.name, t, false), format && shownName(format, t, false), runStatusText(row, t)].filter(Boolean).join(" · ");
}

function ending(before: Phase, after: Phase, t: Translator): string[] {
  if (after.name === "done") return [t("saidConverted", { name: subject(after, t), format: formatShortName(after.to, t) })];
  if (after.name === "ready" && after.lastOutcome === "stopped") return [t("stoppedLine")];
  if (after.name === "sheets" || after.name === "frames") {
    const count = after.results.filter(failed).length;
    const stopped = after.results.some((result) => result.error?.kind === "cancelled");
    return [fanoutTitle(after, t), ...(stopped ? [t("statusStopped")] : []), ...(count > 0 ? [t("failedSuffix", { count })] : [])];
  }
  if (after.name === "plan" && before.name === "plan" && before.operationId === after.operationId) {
    const { failed: count } = tally(after);
    const { lossy } = planChanges(after, t);
    return [planEnding(after, t), ...(count > 0 ? [t("planFailedHeading", { count })] : []), ...(lossy > 0 ? [t("planLossy", { count: lossy })] : [])];
  }
  return [];
}

export function phaseSaid(before: Phase, after: Phase, sameConversion: boolean, t: Translator): string | null {
  if (sameConversion && before.name === "converting" && after.name === "converting") {
    return after.stage === "checking" && before.stage !== "checking" ? t("checkingFile") : null;
  }
  if (sameConversion && isBusy(before) !== isBusy(after)) {
    return isBusy(after) ? t("progressAria", { name: subject(after, t) }) : ending(before, after, t).join(" · ");
  }
  return after.name === "plan" && !after.started && !(before.name === "plan" && before.plan === after.plan) ? planOpened(after, t) : null;
}
