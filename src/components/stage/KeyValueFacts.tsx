import type { ReactNode } from "react";
import { useT } from "../../hooks/useI18n";

export type FactRow = { label: string; value: ReactNode; leftOut?: boolean; plain?: boolean };

export function KeyValueFacts({ label, rows }: { label: string; rows: FactRow[] }) {
  const t = useT();
  return (
    <div className="kvfacts" role="group" aria-label={label}>
      <dl className="kv kv--big">
        {rows.map((row, index) => (
          <div key={index} data-left-out={row.leftOut ? "" : undefined}>
            <dt dir={row.plain ? "ltr" : undefined}>{row.label}</dt>
            <dd>
              {row.value}
              {row.leftOut && (
                <span className="kv__mark">
                  <span className="icon icon--warning" aria-hidden="true" />
                  {t("factLeftOut")}
                </span>
              )}
            </dd>
          </div>
        ))}
      </dl>
    </div>
  );
}
