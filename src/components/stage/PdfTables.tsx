import { useId } from "react";
import { useT } from "../../hooks/useI18n";
import { useOutlineMark } from "../../hooks/useInspect";
import type { PdfInspection } from "../../ipc.generated";
import { FactGrid, Untrusted } from "./FactList";
import { StageCaption } from "./StageCaption";

export function PdfTables({ pdf, name }: { pdf: PdfInspection; name: string }) {
  const t = useT();
  const id = useId();
  const mark = useOutlineMark();
  const tables = pdf.pdfTables ?? [];
  if (tables.length === 0) return <p className="data__caption pdftables__none">{t("pdfTablesNone")}</p>;
  const cut = tables.some((table) => table.rows > table.firstRows.length);
  const shownRows = Math.max(...tables.map((table) => table.firstRows.length));
  return (
    <>
      <div className="data factlist pdftables">
        <div className="data__frame">
          <div className="data__scroll" tabIndex={0} role="region" aria-label={t("pdfTablesOf", { name })}>
            {tables.map((table, index) => (
              <section key={index} className="pdftables__table" data-confidence={table.confidence} {...mark(`table-${index}`)}>
                <h3 className="pdftables__rule" id={`${id}-${index}`}>
                  <span>
                    <Untrusted text={table.name} />
                  </span>
                  <span>{t("previewPage", { page: table.page })}</span>
                  <span>{t("rowCount", { count: table.rows })}</span>
                  <span>{t("columnCount", { count: table.columns })}</span>
                  {table.confidence === "low" && (
                    <span className="kv__mark">
                      <span className="icon icon--warning" aria-hidden="true" />
                      {t("pdfTableLowConfidence")}
                    </span>
                  )}
                </h3>
                <FactGrid
                  labelledBy={`${id}-${index}`}
                  rows={table.firstRows.map((row) => row.map((cell) => <Untrusted text={cell} />))}
                />
              </section>
            ))}
          </div>
        </div>
      </div>
      <StageCaption
        items={[
          t("captionPdfTables"),
          ...(pdf.tables > tables.length ? [t("pdfTablesFirst", { shown: tables.length, tables: pdf.tables })] : []),
          ...(cut ? [t("pdfTableRowsFirst", { count: shownRows })] : []),
        ]}
      />
    </>
  );
}
