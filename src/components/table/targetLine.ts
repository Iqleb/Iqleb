import { GUESSED_INPUTS, TEXT_TARGETS, type ColumnTypesDefault } from "../../columnTypes";
import { formatShortName } from "../../formats";
import type { TKey, Translator } from "../../i18n";
import type { UiType } from "../../ipc.generated";
import { storageType } from "../../storage";

type CardLine = { text: string; code?: string; after?: string };

const CELL_KEYS: Readonly<Record<UiType, TKey>> = {
  integer: "cellStoresNumber",
  float: "cellStoresNumber",
  string: "cellStoresText",
  boolean: "cellStoresBoolean",
  date: "cellStoresDate",
  timestamp: "cellStoresTimestamp",
  binary: "cellStoresText",
  nested: "cellStoresText",
};

const WRITTEN_KEYS: Readonly<Record<UiType, TKey>> = {
  integer: "writtenAsNumber",
  float: "writtenAsNumber",
  string: "writtenAsText",
  boolean: "writtenAsBoolean",
  date: "writtenAsIsoDate",
  timestamp: "writtenAsIsoTimestamp",
  binary: "writtenAsBase64",
  nested: "writtenAsJsonText",
};

const WHY_KEYS: Readonly<Partial<Record<UiType, TKey>>> = {
  binary: "writtenBase64Why",
  nested: "writtenJsonWhy",
};

const COLUMNAR_TARGETS = ["parquet", "arrow", "avro", "orc"];
const CELL_TARGETS = ["xlsx", "ods"];
const SAMPLED_INPUTS = [...GUESSED_INPUTS, "json", "jsonl"];
const SHEET_INPUTS = ["xlsx", "xls", "xlsb", "ods"];
export const SCHEMA_INPUTS: readonly string[] = ["parquet", "arrow", "avro", "orc"];
const TIME_OF_DAY = /^\d{1,2}:\d{2}(:\d{2}(\.\d+)?)?$/;
const ZERO_PADDED = /^0\d+$/;
const SLOT = "\u0000";

const appName = (target: string, t: Translator) => (target === "xlsx" ? "Excel" : formatShortName(target, t));

export function targetLines(
  type: UiType,
  arrowType: string | undefined,
  target: string,
  allText: boolean,
  t: Translator,
): CardLine[] {
  const format = formatShortName(target, t);
  if (target === "parquet" || target === "arrow") {
    const code = storageType(arrowType, target);
    if (!code) return [];
    const [text, after = ""] = t("storedInAs", { format, datatype: SLOT }).split(SLOT);
    return [{ text, code, after }];
  }
  if (CELL_TARGETS.includes(target)) return [{ text: t(CELL_KEYS[type], { app: appName(target, t) }) }];
  if (!TEXT_TARGETS.includes(target)) return [];
  if (allText) return [{ text: t("writtenAsText", { format }) }];
  const why = WHY_KEYS[type];
  return [{ text: t(WRITTEN_KEYS[type], { format }) }, ...(why ? [{ text: t(why, { format }) }] : [])];
}

export function sourceLines(
  format: string,
  type: UiType,
  values: readonly (string | null)[],
  allText: boolean,
  t: Translator,
): string[] {
  if (SHEET_INPUTS.includes(format)) return [t("typeSourceSheet")];
  if (SCHEMA_INPUTS.includes(format)) return [t("typeSourceSchema")];
  if (!SAMPLED_INPUTS.includes(format)) return [];
  if (allText && GUESSED_INPUTS.includes(format)) return [t("typeSourceKept")];
  const holds = (pattern: RegExp) => type === "string" && values.some((value) => value !== null && pattern.test(value));
  if (holds(TIME_OF_DAY)) return [t("timeOfDayIsText")];
  return [t("typeSourceGuessed"), ...(holds(ZERO_PADDED) ? [t("leadingZerosKept")] : [])];
}

type CaptionCopy = { sentence: string; title: string; lines: string[] };

export function perColumnCopy(target: string, changeable: boolean, t: Translator): CaptionCopy | null {
  const typed = captionCopy(target, false, t);
  if (!typed) return null;
  const title = t("planTypesPerColumn");
  const guessed = ![...COLUMNAR_TARGETS, ...CELL_TARGETS, ...TEXT_TARGETS].includes(target);
  return { sentence: guessed ? title : typed.sentence, title, lines: changeable ? [t("outlineChangeTypes")] : [] };
}

export function captionCopy(target: string, allText: boolean, t: Translator): CaptionCopy | null {
  if (target === "") return null;
  const format = formatShortName(target, t);
  const app = appName(target, t);
  if (COLUMNAR_TARGETS.includes(target))
    return allText
      ? {
          sentence: t("captionColumnarText", { format }),
          title: t("cardColumnarTextTitle"),
          lines: [t("cardSpelled"), t("cardColumnarText2", { format })],
        }
      : {
          sentence: t("captionColumnarTyped", { format }),
          title: t("cardColumnarTypedTitle", { format }),
          lines: [t("cardColumnarTyped1"), t("cardColumnarTyped2", { format }), t("cardKeepsWrittenColumnar")],
        };
  if (CELL_TARGETS.includes(target))
    return allText
      ? {
          sentence: t("captionCellsText", { app }),
          title: t("cardCellsTextTitle"),
          lines: [t("cardSpelled"), t("cardCellsText2", { app })],
        }
      : {
          sentence: t("captionCellsTyped", { app }),
          title: t("cardCellsTypedTitle", { app }),
          lines: [t("cardCellsTyped1"), ...(target === "xlsx" ? [t("cardExcelLimits")] : []), t("cardKeepsWrittenCells")],
        };
  if (TEXT_TARGETS.includes(target))
    return allText
      ? {
          sentence: t("captionTextKept", { format }),
          title: t("cardTextKeptTitle", { format }),
          lines: [t("cardTextKept1"), t("cardTextKept2")],
        }
      : {
          sentence: t("captionTextTyped", { format }),
          title: t("cardTextTypedTitle"),
          lines: [t("cardTextTyped1"), t("cardKeepsWritten")],
        };
  return allText
    ? { sentence: t("captionOtherText", { format }), title: t("cardOtherTextTitle"), lines: [t("cardSpelled")] }
    : { sentence: t("captionOtherTyped", { format }), title: t("cardOtherTypedTitle"), lines: [t("cardKeepsWritten")] };
}

export function captionSource(
  setting: ColumnTypesDefault,
  touched: boolean,
  allText: boolean,
  target: string,
  t: Translator,
): string {
  if (touched) return t("sourceSetForFile");
  if (setting === "text") return t("sourceTextAlways");
  if (setting === "guessed") return t("sourceGuessedAlways");
  return allText ? t("sourceTextTargets") : t("sourceGuessedForTarget", { format: appName(target, t) });
}
