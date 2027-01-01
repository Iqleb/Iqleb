import type { Translator } from "./i18n";

export type EtaState = {
  startedAt: number;
  key: string | null;
  resetAt: number;
  resetPercent: number;
  lastPercent: number;
  shown: number | null;
  shownAt: number;
};

export type TimeLeft = number | "finishing" | null;

const HIDE_FOR_MS = 3000;
const HIDE_BELOW_PERCENT = 3;
const SETTLE_MS = 1000;

export function initialEta(now: number): EtaState {
  return { startedAt: now, key: null, resetAt: now, resetPercent: 0, lastPercent: 0, shown: null, shownAt: now };
}

function smooth(prior: number, raw: number): number {
  if (prior <= 0 || raw <= prior / 2) return raw;
  const diff = raw - prior;
  if (Math.abs(diff) < 5 || Math.abs(diff / prior) < 0.05) return prior;
  return prior + (diff < 0 ? 0.3 : 0.1) * diff;
}

export function stepEta(state: EtaState, now: number, percent: number | null, key: string): EtaState {
  if (percent === null) return { ...state, key, shown: null, shownAt: now };
  if (key !== state.key || percent < state.lastPercent) {
    return { ...state, key, resetAt: now, resetPercent: percent, lastPercent: percent, shown: null, shownAt: now };
  }
  const done = percent - state.resetPercent;
  const elapsed = now - state.resetAt;
  if (now - state.startedAt < HIDE_FOR_MS || percent < HIDE_BELOW_PERCENT || done <= 0 || elapsed < SETTLE_MS) {
    return { ...state, lastPercent: percent, shown: null, shownAt: now };
  }
  const raw = ((elapsed / done) * (100 - percent)) / 1000;
  const prior = state.shown === null ? null : Math.max(0, state.shown - (now - state.shownAt) / 1000);
  return { ...state, lastPercent: percent, shown: prior === null ? raw : smooth(prior, raw), shownAt: now };
}

export function timeLeft(state: EtaState, percent: number | null): TimeLeft {
  if (state.shown === null || percent === null) return null;
  return percent >= 99.5 || state.shown < 1 ? "finishing" : state.shown;
}

export function timeLeftText(left: number | "finishing", t: Translator): string {
  if (left === "finishing") return t("finishing");
  const seconds = left <= 10 ? Math.ceil(left) : Math.ceil(left / 5) * 5;
  if (seconds >= 60) return t("timeLeftShort", { time: t("aboutMinutes", { count: Math.round(left / 60) }) });
  return t("timeLeftShort", { time: t("aboutSeconds", { count: seconds }) });
}
