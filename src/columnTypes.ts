import { pathFormat } from "./formats";
import type { TKey } from "./i18n";

export type ColumnTypesDefault = "byTarget" | "guessed" | "text";

export const COLUMN_TYPES_DEFAULTS: readonly ColumnTypesDefault[] = ["byTarget", "guessed", "text"];

export const COLUMN_TYPE_KEYS: Record<ColumnTypesDefault, TKey> = {
  byTarget: "columnTypesByTarget",
  guessed: "columnTypesGuessed",
  text: "columnTypesText",
};

export const TEXT_TARGETS: readonly string[] = ["csv", "tsv", "psv", "delimited-text"];

export const GUESSED_INPUTS: readonly string[] = ["csv", "tsv", "psv", "txt", "fwf"];

export const isColumnTypesDefault = (value: unknown): value is ColumnTypesDefault =>
  COLUMN_TYPES_DEFAULTS.includes(value as ColumnTypesDefault);

export const allTextFor = (setting: ColumnTypesDefault, target: string): boolean =>
  setting === "text" || (setting === "byTarget" && TEXT_TARGETS.includes(target));

export const allTextForPath = (setting: ColumnTypesDefault, target: string, path: string): boolean =>
  GUESSED_INPUTS.includes(pathFormat(path) ?? "") && allTextFor(setting, target);

export const storedColumnTypesDefault = (settings: Record<string, unknown>): ColumnTypesDefault =>
  isColumnTypesDefault(settings.columnTypesDefault)
    ? settings.columnTypesDefault
    : settings.allStringsDefault === true
      ? "text"
      : "byTarget";

export const presetColumnTypes = (entry: Record<string, unknown>): ColumnTypesDefault | undefined =>
  isColumnTypesDefault(entry.columnTypesDefault)
    ? entry.columnTypesDefault
    : typeof entry.allStringsDefault === "boolean"
      ? entry.allStringsDefault
        ? "text"
        : "guessed"
      : undefined;
