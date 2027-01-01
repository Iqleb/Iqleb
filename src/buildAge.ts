import { appInfo } from "./platform";
import { updatePageUrl } from "./updateOffer";

const DAY_MS = 86_400_000;
const STALE_AFTER_DAYS = 120;

export function isStaleRelease(releaseDate: string | undefined, now: number): boolean {
  if (!releaseDate || !/^\d{4}-\d{2}-\d{2}$/.test(releaseDate)) return false;
  const released = Date.parse(releaseDate);
  if (Number.isNaN(released) || new Date(released).toISOString().slice(0, 10) !== releaseDate) return false;
  return Math.floor(now / DAY_MS) - released / DAY_MS > STALE_AFTER_DAYS;
}

export function buildAgeReminder(now: number, dismissedFor: string | null): boolean {
  const info = appInfo();
  return !!info && updatePageUrl() !== undefined && dismissedFor !== info.version && isStaleRelease(info.releaseDate, now);
}
