import { useEffect, useRef, useState } from "react";
import { isCancellation } from "../i18n";
import { XLSX_MAX_DATA_ROWS } from "../messages";
import { XLSX_MAX_SHEETS, type SplitRequest } from "../split";
import { useSplitPlan } from "./useSplitPlan";

export type RowQuestion =
  | { status: "counting"; operationId: string; rows: number; percent: number | null }
  | { status: "asked"; rows: number; atLeast: boolean; sheets: number | null };

const asked = (rows: number): RowQuestion => {
  const sheets = Math.ceil(rows / XLSX_MAX_DATA_ROWS);
  return { status: "asked", rows, atLeast: false, sheets: sheets > XLSX_MAX_SHEETS ? null : sheets };
};

export function useRowQuestion(scope: string, request: SplitRequest | null, onFits: (unattended: boolean) => void) {
  const key = request && `${scope}\n${JSON.stringify(request)}`;
  const [held, setHeld] = useState<{ key: string | null; rows: number | null; unattended: boolean } | null>(null);
  const live = held !== null && key !== null && held.key === key ? held : null;
  const count = useSplitPlan(live?.rows === null ? request : null, 0);
  const start = useRef(onFits);
  start.current = onFits;
  const counted = count?.status === "ready" ? count.plan : null;
  const tooLong = counted !== null && (counted.tooManySheets || counted.sheets.length > 1);
  const settled = count !== null && count.status !== "counting" && !tooLong;
  const cancelled = count?.status === "refused" && isCancellation(count.error);

  useEffect(() => {
    if (held === null || (live !== null && !settled)) return;
    setHeld(null);
    if (live !== null && !cancelled) start.current(live.unattended);
  }, [held, live, settled, cancelled]);

  const question: RowQuestion | null =
    live === null || settled
      ? null
      : live.rows !== null
        ? asked(live.rows)
        : count?.status === "counting"
          ? count
          : counted?.rows
            ? asked(counted.rows)
            : { status: "asked", rows: XLSX_MAX_SHEETS * XLSX_MAX_DATA_ROWS, atLeast: true, sheets: null };

  return {
    question,
    unattended: held?.unattended ?? false,
    ask: (rows: number | null, unattended: boolean) => setHeld({ key, rows, unattended }),
    dismiss: () => setHeld(null),
  };
}
