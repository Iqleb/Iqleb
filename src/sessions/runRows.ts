import type { HistoryEntry } from "../ipc.generated";
import type { Translator } from "../i18n";
import { formatShortName } from "../formats";
import { formatClock, formatDay } from "../numbers";
import type { Phase } from "../state";
import { outcomeOf, statusWord, storedOutcome } from "../status";
import { MIXED, failed as isFailed, planItems, planTarget, tally } from "../components/plan/model";
import { isKept, phaseName, phasePath, type Conversion } from "./conversions";

export type RunStatus = "done" | "converting" | "failed" | "stopped" | "waiting";

export type RunRow = {
  id: string;
  name: string;
  folder?: string;
  to: string;
  status: RunStatus;
  failures: boolean;
  partly?: { done: number; total: number };
  at: number;
  selected: boolean;
  conversionId: string | null;
  entry: HistoryEntry | null;
};

type RunGroup = { day: number; daysAgo: number; at: number; rows: RunRow[] };

const DAY_MS = 86_400_000;

function dayNumber(at: number): number {
  const date = new Date(at);
  return Math.round(Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / DAY_MS);
}

export function daysAgo(at: number, now: number): number {
  return Math.max(0, dayNumber(now) - dayNumber(at));
}

function liveStatus(phase: Phase): RunStatus {
  const word = statusWord(phase);
  if (word === "checking") return "converting";
  return word === "ready" || word === "reading" ? "waiting" : word;
}

function liveOutcome(phase: Phase) {
  if (phase.name === "plan" && phase.finished) {
    const { written, total, failed } = tally(phase);
    return outcomeOf(written, total, failed);
  }
  const results = (phase.name === "sheets" || phase.name === "frames") && phase.finished ? phase.results.filter((result) => !result.skipped) : [];
  return outcomeOf(results.filter((result) => result.ok).length, results.length, results.filter(isFailed).length);
}

function liveTarget(conversion: Conversion, selected: boolean, target: string): string {
  const { phase } = conversion;
  if ("to" in phase) return phase.to;
  if (phase.name === "plan") return planTarget(phase.started ? phase.items : planItems(phase));
  return selected ? target : (conversion.target ?? "");
}

function folderAround(name: string, path: string | null | undefined): string | undefined {
  const parts = path?.split(/[\\/]/) ?? [];
  return parts[parts.lastIndexOf(name) - 1];
}

export function runRows(
  conversions: readonly Conversion[],
  selectedId: string,
  history: readonly HistoryEntry[],
  target: string,
): RunRow[] {
  const selected = conversions.find((conversion) => conversion.id === selectedId);
  const pastId = selected?.phase.name === "past" ? selected.phase.entry.id : null;
  const live = conversions
    .filter((conversion) => isKept(conversion.phase))
    .map((conversion) => ({
      id: conversion.id,
      name: phaseName(conversion.phase),
      folder: folderAround(phaseName(conversion.phase), phasePath(conversion.phase)),
      to: liveTarget(conversion, conversion.id === selectedId, target),
      status: liveStatus(conversion.phase),
      ...liveOutcome(conversion.phase),
      at: conversion.createdAt,
      selected: conversion.id === selectedId,
      conversionId: conversion.id,
      entry: null,
    }));
  const covered = new Set(conversions.flatMap((conversion) => (isKept(conversion.phase) ? conversion.runIds : [])));
  const past = history
    .filter((entry) => !covered.has(entry.id))
    .map((entry) => ({
      id: entry.id,
      name: entry.name,
      folder: folderAround(entry.name, entry.inputs[0]),
      to: entry.to,
      status: entry.status,
      ...storedOutcome(entry),
      at: entry.finishedAt,
      selected: entry.id === pastId,
      conversionId: null,
      entry,
    }));
  return [...live.reverse(), ...past].sort((a, b) => b.at - a.at);
}

export function groupByDay(rows: readonly RunRow[], now: number): RunGroup[] {
  const groups: RunGroup[] = [];
  for (const row of rows) {
    const ago = daysAgo(row.at, now);
    const last = groups[groups.length - 1];
    if (last && last.daysAgo === ago) {
      last.day = dayNumber(row.at);
      last.rows.push(row);
    } else groups.push({ day: dayNumber(row.at), daysAgo: ago, at: row.at, rows: [row] });
  }
  return groups;
}

export function dayLabel(group: Pick<RunGroup, "daysAgo" | "at">, now: number, t: Translator): string {
  if (group.daysAgo === 0) return t("dayToday");
  if (group.daysAgo === 1) return t("dayYesterday");
  return formatDay(t.lang, group.at, new Date(group.at).getFullYear() !== new Date(now).getFullYear());
}

export function whenText(at: number, now: number, t: Translator): string {
  const time = formatClock(t.lang, at);
  const ago = daysAgo(at, now);
  if (ago === 0) return t("whenToday", { time });
  if (ago === 1) return t("whenYesterday", { time });
  return `${dayLabel({ daysAgo: ago, at }, now, t)} ${time}`;
}

export function hasMark(row: Pick<RunRow, "status" | "failures">): boolean {
  return row.status === "failed" || (row.status !== "converting" && row.failures);
}

export function runFormat({ to }: Pick<RunRow, "to">, t: Translator): string {
  return to && (to === MIXED ? t("planMixed") : formatShortName(to, t));
}

export function runStatusText({ status, failures, partly }: Pick<RunRow, "status" | "failures" | "partly">, t: Translator): string {
  const counts = partly ? [t("statusPartly", partly)] : [];
  if (status === "stopped" && failures) return [t("statusStoppedFailures"), ...counts].join(" · ");
  return counts[0] ?? t(RUN_STATUS_KEY[status]);
}

const RUN_STATUS_KEY = {
  done: "statusDone",
  converting: "statusConverting",
  failed: "statusFailed",
  stopped: "statusStopped",
  waiting: "statusWaiting",
} as const;
