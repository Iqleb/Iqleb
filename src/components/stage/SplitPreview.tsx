import { useId } from "react";
import type { SplitPlanState } from "../../hooks/useSplitPlan";
import { useT } from "../../hooks/useI18n";
import { errorBody, type Translator } from "../../i18n";
import { displayName } from "../../names";
import { formatNumber } from "../../numbers";
import type { Split } from "../../split";
import { SplitField } from "../options/SplitField";
import { FactList } from "./FactList";

export function splitRefusal(split: Split | null, plan: SplitPlanState | null, t: Translator): string | null {
  if (plan?.status === "refused") return errorBody(t, plan.error);
  if (plan?.status === "ready" && plan.plan.tooManySheets) return t(split?.by === "rows" ? "splitTooManyRows" : "splitTooMany", { limit: plan.plan.sheetLimit });
  return null;
}

export function splitBlocks(split: Split | null, plan: SplitPlanState | null, t: Translator): string | null {
  if (split?.by === "column" && split.column === null) return t("splitChooseColumn");
  const held = plan?.status === "refused" ? plan.error.fields.detailTag === "split-column-not-found" : true;
  return held ? splitRefusal(split, plan, t) : null;
}

export function SplitPreview({ split, setSplit, columns, plan }: {
  split: Split;
  setSplit: (next: Split | null) => void;
  columns: readonly string[];
  plan: SplitPlanState | null;
}) {
  const t = useT();
  const refusalId = useId();
  const refusal = splitRefusal(split, plan, t);
  const ready = plan?.status === "ready" && !plan.plan.tooManySheets ? plan.plan : null;
  const summary = ready
    ? [t("splitSheetCount", { count: ready.sheets.length }), t("rowCount", { count: ready.rows ?? 0 })].join(" · ")
    : plan?.status === "counting"
      ? plan.rows > 0
        ? t("readingRow", { row: plan.rows })
        : t("countingRows")
      : "";
  return (
    <div className="splitplan">
      <SplitField split={split} setSplit={setSplit} columns={columns} describedBy={refusal === null ? undefined : refusalId} invalid={refusal !== null} focused={split.by === "column" && split.column === null} />
      <p className="data__caption" role={plan?.status === "counting" ? undefined : "status"}>
        {summary}
      </p>
      {refusal !== null && (
        <p id={refusalId} className="splitplan__refusal" role="alert">
          {refusal}
        </p>
      )}
      {ready && (
        <FactList
          label={t("splitPreviewLabel")}
          columns={[t("sheet"), t("splitRowsColumn")]}
          numbers={[1]}
          rows={ready.sheets.map((sheet) => [
            <>
              <bdi>{displayName(sheet.name)}</bdi>
              {sheet.followOn && <span className="splitplan__more"> {t("splitContinued")}</span>}
            </>,
            formatNumber(t.lang, sheet.rows),
          ])}
        />
      )}
    </div>
  );
}
