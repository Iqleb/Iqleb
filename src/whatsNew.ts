import type { TKey } from "./i18n";

export const HIGHLIGHTS_VERSION = "0.1.0";

export const HIGHLIGHT_KEYS: readonly TKey[] = ["whatsNewTables", "whatsNewOther", "whatsNewLocal"];

type Version = [number, number, number];

function parse(value: unknown): Version | null {
  if (typeof value !== "string") return null;
  const found = /^(\d+)\.(\d+)\.(\d+)(?:[-+].*)?$/.exec(value);
  return found && [Number(found[1]), Number(found[2]), Number(found[3])];
}

const compare = (a: Version, b: Version) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2];

export function whatsNew(
  stored: unknown,
  installed: string | undefined,
  highlights = HIGHLIGHTS_VERSION,
): { show: boolean; record: string | null } {
  const current = parse(installed);
  if (!installed || !current) return { show: false, record: null };
  const seen = parse(stored);
  if (!seen) return { show: false, record: installed };
  if (compare(seen, current) >= 0) return { show: false, record: null };
  const written = parse(highlights);
  return { show: !!written && compare(seen, written) < 0 && compare(written, current) <= 0, record: installed };
}
