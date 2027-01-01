import { COMPRESSION_EXTENSIONS } from "./formats";
import type { ColumnTypeArg, DesktopInspection, DialectArgs, SplitArg } from "./ipc.generated";
import { XLSX_MAX_DATA_ROWS } from "./messages";
import { baseName } from "./state";

export const XLSX_MAX_SHEETS = 200;

export type Split = { by: "rows" } | { by: "column"; column: string | null };

export type SplitRequest = {
  input: string;
  sheet?: string;
  dialect?: DialectArgs;
  columnTypes?: ColumnTypeArg[];
  split: SplitArg;
};

export const splitArg = (split: Split | null): SplitArg | undefined =>
  split === null ? undefined : split.by === "rows" ? split : split.column === null ? undefined : { by: "column", column: split.column };

export const splitOver = (split: Split | null, columns: readonly { name: string }[]): Split | null =>
  split?.by === "column" && !columns.some(({ name }) => name === split.column) ? { by: "column", column: null } : split;

export const canSplit = (info: DesktopInspection, target: string, allSheets: boolean): boolean =>
  target === "xlsx" && info.family === "tabular" && !allSheets;

const ONE_ROW_PER_LINE = ["csv", "tsv", "psv", "fwf", "jsonl"];

export function mayOutgrowSheet(path: string, info: DesktopInspection): boolean {
  if (info.rowCount !== null) return info.rowCount > XLSX_MAX_DATA_ROWS;
  const wrapped = COMPRESSION_EXTENSIONS.includes(baseName(path).split(".").pop()?.toLowerCase() ?? "");
  return wrapped || !ONE_ROW_PER_LINE.includes(info.format) || info.fileBytes === null || info.fileBytes > XLSX_MAX_DATA_ROWS;
}
