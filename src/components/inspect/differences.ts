export type Sample = readonly (readonly (string | null)[])[];

export type CellDifference = {
  stored: string | null;
  written: string | null;
  same: string;
  added: string;
  removed: string;
};

export type Differences = {
  cells: (CellDifference | null)[][];
  columns: number[];
  total: number;
};

function sharedLength(a: string, b: string): number {
  let at = 0;
  while (at < a.length && at < b.length && a[at] === b[at]) at++;
  const last = a.charCodeAt(at - 1);
  return at > 0 && last >= 0xd800 && last <= 0xdbff ? at - 1 : at;
}

export function differences(stored: Sample, written: Sample): Differences {
  const columns: number[] = Array.from({ length: Math.max(0, ...stored.map((row) => row.length)) }, () => 0);
  let total = 0;
  const cells = stored.map((row, r) =>
    row.map((value, c) => {
      const source = written[r]?.[c] ?? null;
      if (source === value) return null;
      const kept = value ?? "";
      const wrote = source ?? "";
      const shared = sharedLength(kept, wrote);
      columns[c]++;
      total++;
      return { stored: value, written: source, same: kept.slice(0, shared), added: kept.slice(shared), removed: wrote.slice(shared) };
    }),
  );
  return { cells, columns, total };
}

export const sameShape = (stored: Sample, written: Sample): boolean =>
  stored.length === written.length && stored.every((row, r) => row.length === written[r].length);
