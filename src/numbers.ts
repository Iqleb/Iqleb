import type { Lang } from "./i18n";
import { LANGUAGES } from "./locales";

const formatters = new Map<string, Intl.NumberFormat>();

export function formatNumber(lang: Lang, value: number, fractionDigits = 0): string {
  const key = `${lang}:${fractionDigits}`;
  let formatter = formatters.get(key);
  if (!formatter) {
    formatter = new Intl.NumberFormat(LANGUAGES[lang].numberTag, {
      minimumFractionDigits: fractionDigits,
      maximumFractionDigits: fractionDigits,
      ...(fractionDigits > 0 && { useGrouping: false }),
    });
    formatters.set(key, formatter);
  }
  return formatter.format(value);
}

export function formatDate(lang: Lang, isoDate: string): string {
  const date = new Date(isoDate);
  if (Number.isNaN(date.getTime())) return isoDate;
  return new Intl.DateTimeFormat(LANGUAGES[lang].dateTag, {
    day: "numeric",
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  }).format(date);
}

export function formatClock(lang: Lang, at: number): string {
  return new Intl.DateTimeFormat(LANGUAGES[lang].numberTag, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }).format(at);
}

export function formatDay(lang: Lang, at: number, withYear: boolean): string {
  return new Intl.DateTimeFormat(LANGUAGES[lang].dateTag, {
    day: "numeric",
    month: "short",
    ...(withYear && { year: "numeric" }),
  }).format(at);
}
