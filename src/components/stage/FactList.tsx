import type { ReactNode } from "react";
import { useT } from "../../hooks/useI18n";
import { useOutlineMark } from "../../hooks/useInspect";

export function FactList({
  label,
  columns,
  numbers,
  rows,
  foot,
  marked,
}: {
  label: string;
  columns: string[];
  numbers?: number[];
  rows: ReactNode[][];
  foot?: string;
  marked?: boolean;
}) {
  return (
    <div className="data factlist">
      <div className="data__frame">
        <div className="data__scroll" tabIndex={0} role="region" aria-label={label}>
          <FactGrid columns={columns} numbers={numbers} rows={rows} foot={foot} marked={marked} />
        </div>
      </div>
    </div>
  );
}

export function FactGrid({
  columns,
  numbers = [],
  rows,
  foot,
  marked,
  labelledBy,
}: {
  columns?: string[];
  numbers?: number[];
  rows: ReactNode[][];
  foot?: string;
  marked?: boolean;
  labelledBy?: string;
}) {
  const t = useT();
  const mark = useOutlineMark();
  const numeric = (column: number) => (numbers.includes(column) ? "" : undefined);
  return (
    <table className="grid" aria-labelledby={labelledBy}>
      {columns && (
        <thead>
          <tr>
            <th scope="col" className="data__row">
              <span className="visually-hidden">{t("rowNumber")}</span>
            </th>
            {columns.map((column, c) => (
              <th key={column} scope="col" data-number={numeric(c)}>
                {column}
              </th>
            ))}
          </tr>
        </thead>
      )}
      <tbody>
        {rows.map((row, r) => (
          <tr key={r} {...(marked ? mark(`row-${r}`) : undefined)}>
            <th scope="row" className="data__row">
              {r + 1}
            </th>
            {row.map((cell, c) => (
              <td key={c} data-number={numeric(c)}>
                {cell}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
      {foot !== undefined && columns && (
        <tfoot>
          <tr>
            <td className="data__row" />
            <td colSpan={columns.length}>{foot}</td>
          </tr>
        </tfoot>
      )}
    </table>
  );
}

export function Ltr({ children }: { children: ReactNode }) {
  return <span dir="ltr">{children}</span>;
}

export function Untrusted({ text, italic }: { text: string; italic?: boolean }) {
  const Tag = italic ? "i" : "span";
  return (
    <Tag className="factlist__text" dir="auto">
      {text}
    </Tag>
  );
}
