import type { Translator } from "./i18n";
import type { DesktopInspection, ReadingSource } from "./ipc.generated";
import { separatorName } from "./messages";
import { shownName } from "./shownName";
import { holdsTables } from "./state";

export const READING_SOURCE_KEYS = {
  chosen: "readingSourceChosen",
  declared: "readingSourceDeclared",
  detected: "readingSourceDetected",
  default: "readingSourceDefault",
} as const satisfies Record<ReadingSource, string>;

export function readingFacts(info: DesktopInspection, t: Translator): string[] {
  const reading = info.textReading;
  const facts: string[] = [];
  if (reading) {
    facts.push(
      t("inspectFactSourced", {
        option: t("inputEncoding"),
        value: reading.encoding,
        source: t(READING_SOURCE_KEYS[reading.encodingSource]),
      }),
    );
    if (reading.delimiter !== null) {
      facts.push(
        t("inspectFactSourced", {
          option: t("delimiter"),
          value: separatorName(reading.delimiter, t),
          source: t(READING_SOURCE_KEYS[reading.delimiterSource]),
        }),
      );
    }
  }
  if (info.inspectedSheet) {
    facts.push(
      t("inspectFactLabelled", {
        option: t(holdsTables(info.format) ? "table" : "sheet"),
        value: shownName(info.inspectedSheet, t, false),
      }),
    );
  }
  return facts;
}
