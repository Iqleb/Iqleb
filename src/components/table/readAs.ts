import type { ColumnTypeArg, NoteDetail, ReadAs, UiType } from "../../ipc.generated";

export type GuessedType = { name: string; type: UiType };
export type DeclaredFallback = { column: string; readAs: ReadAs; line: number | null };

export const NO_TYPES: readonly ColumnTypeArg[] = [];

export const READ_AS_TYPES: Readonly<Record<ReadAs, UiType>> = {
  text: "string",
  int64: "integer",
  float64: "float",
  boolean: "boolean",
  date32: "date",
  timestamp: "timestamp",
};

export const READ_AS = Object.keys(READ_AS_TYPES) as readonly ReadAs[];

const ENGINE_LABELS: Readonly<Record<string, ReadAs>> = {
  Text: "text",
  Int64: "int64",
  Float64: "float64",
  Boolean: "boolean",
  Date32: "date32",
  "Timestamp(us)": "timestamp",
};

export const readAsOf = (type: UiType | undefined): ReadAs | null => READ_AS.find((readAs) => READ_AS_TYPES[readAs] === type) ?? null;

export function modeReadAs(allStrings: boolean, guessed: readonly GuessedType[] | null, name: string): ReadAs | null {
  return allStrings ? "text" : readAsOf(guessed?.find((column) => column.name === name)?.type);
}

export function chooseType(
  hand: readonly ColumnTypeArg[],
  name: string,
  readAs: ReadAs,
  mode: ReadAs | null,
): readonly ColumnTypeArg[] {
  const current = hand.find((column) => column.name === name);
  if (current?.readAs === readAs || (!current && readAs === mode)) return hand;
  const rest = hand.filter((column) => column.name !== name);
  return readAs === mode ? (rest.length === 0 ? NO_TYPES : rest) : [...rest, { name, readAs }];
}

export function pruneTypes(hand: readonly ColumnTypeArg[], names: readonly string[]): readonly ColumnTypeArg[] {
  const kept = hand.filter((column) => names.includes(column.name));
  return kept.length === hand.length ? hand : kept.length === 0 ? NO_TYPES : kept;
}

export function declaredRequest(
  allStrings: boolean,
  hand: readonly ColumnTypeArg[],
  names: readonly string[],
): { allStrings: boolean; columnTypes: ColumnTypeArg[] } {
  if (hand.length === 0) return { allStrings, columnTypes: [] };
  if (!allStrings) return { allStrings, columnTypes: [...hand] };
  const rest = names.filter((name) => hand.every((column) => column.name !== name));
  return { allStrings: false, columnTypes: [...hand, ...rest.map((name): ColumnTypeArg => ({ name, readAs: "text" }))] };
}

export function declaredFallbacks(details: readonly NoteDetail[]): DeclaredFallback[] {
  return details.flatMap((detail) => {
    const readAs = ENGINE_LABELS[detail.key ?? ""];
    return detail.kind === "declaredTypeFallback" && readAs
      ? detail.columns.map((column) => ({ column, readAs, line: detail.count }))
      : [];
  });
}
