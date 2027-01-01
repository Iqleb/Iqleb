import { COMPRESSION_EXTENSIONS } from "./formats";
import type { Translator } from "./i18n";
import { baseName } from "./state";

const MIB = 1024 * 1024;

const PARQUET_MIB_PER_SECOND: Readonly<Record<string, number>> = {
  csv: 70,
  tsv: 70,
  psv: 70,
  json: 7,
  jsonl: 7,
  xlsx: 1.8,
  sqlite: 11,
};

function compressed(path: string): boolean {
  const extension = baseName(path).split(".").pop()?.toLowerCase() ?? "";
  return COMPRESSION_EXTENSIONS.includes(extension);
}

const AUDIO_TIMES_REAL_TIME: Readonly<Record<string, number>> = {
  wav: 300,
  aiff: 300,
  flac: 80,
};

export function estimateSeconds(
  path: string,
  format: string,
  target: string,
  bytes: number | null,
  durationSeconds: number | null = null,
): number | null {
  const speed = Object.hasOwn(AUDIO_TIMES_REAL_TIME, target) ? AUDIO_TIMES_REAL_TIME[target] : undefined;
  if (speed !== undefined) return durationSeconds === null ? null : durationSeconds / speed;
  const rate = PARQUET_MIB_PER_SECOND[format];
  if (target !== "parquet" || !rate || bytes === null || compressed(path)) return null;
  return bytes / MIB / rate;
}

export function estimateText(seconds: number, t: Translator): string {
  if (seconds < 10) return t("estimateUnder10s");
  if (seconds < 60) return t("estimateUnderMinute");
  const low = Math.max(1, Math.round(seconds / 60));
  return t("estimateMinutes", { low, count: Math.max(low + 1, Math.ceil((2 * seconds) / 60)) });
}
