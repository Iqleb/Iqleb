import { formatShortName } from "../../formats";
import { useT } from "../../hooks/useI18n";
import type { Translator } from "../../i18n";
import type { AppError } from "../../ipc.generated";
import { formatNumber } from "../../numbers";
import type { RefusedValue } from "../table/DataPreview";
import { ERROR_TEXT_ID } from "./ErrorNotice";
import { Tooltip } from "../controls/Tooltip";
import { unlessWaiting } from "../controls/waiting";
import { Bar } from "./ActionBar";
import { TargetList, type Target } from "./TargetList";

type ExcelRefusal = {
  fact: string;
  limit: string;
  chooseTitle?: string;
  mark: RefusedValue | null;
  fixedByText: boolean;
};

const TIME_OF_DAY = "1899-12-31T";
const AFTER_9999 = /^\+?\d{5,}-/;
const A_DATE = /(\d{4,}-\d\d-\d\d)/;

const withWholeDates = (text: string) => text.split(A_DATE).map((part, at) => (at % 2 ? <span key={at}>{part}</span> : part));

export function excelRefusal(error: AppError, t: Translator): ExcelRefusal | null {
  const fields = error.fields ?? {};
  const count = (value: string | undefined) => formatNumber(t.lang, Number(value));
  if (error.kind === "excel-date-out-of-range") {
    const raw = fields.value ?? "";
    const timeOfDay = raw.startsWith(TIME_OF_DAY);
    const late = AFTER_9999.test(raw);
    const value = timeOfDay ? raw.slice(TIME_OF_DAY.length) : raw;
    const column = fields.column ?? "";
    return {
      fact: t("refusedColumnHolds", { column, value }),
      limit: t(timeOfDay ? "excelNoTimeOfDay" : late ? "excelDatesEnd" : "excelDatesStart"),
      chooseTitle: t("chooseFormatDates"),
      mark: {
        column,
        value,
        line: timeOfDay ? t("excelNoTimeOfDay") : t(late ? "excelDateCardLineEnd" : "excelDateCardLine", { value }),
      },
      fixedByText: true,
    };
  }
  if (error.kind === "excel-row-limit")
    return {
      fact:
        fields.atLeast === "true"
          ? t("refusedAtLeastRows", { rows: count(fields.rows) })
          : t("rowCount", { count: Number(fields.rows) }),
      limit: t("sheetHoldsRows"),
      chooseTitle: t("chooseFormatRows"),
      mark: null,
      fixedByText: false,
    };
  if (error.kind === "excel-cell-length") {
    const limit = t("excelCellHolds");
    const length = count(fields.length);
    if (fields.row === "0") return { fact: t("refusedHeaderHolds", { length }), limit, mark: null, fixedByText: false };
    const column = fields.column ?? "";
    return {
      fact: fields.line
        ? t("refusedCellOnLine", { column, length, line: count(fields.line) })
        : t("refusedCellHolds", { column, length, row: count(fields.row) }),
      limit,
      mark: { column, line: limit },
      fixedByText: false,
    };
  }
  if (error.kind === "excel-column-limit")
    return {
      fact: t("columnCount", { count: Number(fields.columns) }),
      limit: t("excelSheetHoldsColumns"),
      mark: null,
      fixedByText: false,
    };
  return null;
}

export function ExcelRefusalFace({
  refusal,
  name,
  target,
  targets,
  onChoose,
  waitFor,
  onReadAsText,
}: {
  refusal: ExcelRefusal;
  name: string;
  target: string;
  targets: Target[];
  onChoose: (target: string) => void;
  waitFor?: string;
  onReadAsText?: () => void;
}) {
  const t = useT();
  const title = t("readAsTextTitle", { name });
  return (
    <Bar face="failed">
      <div className="bar__row">
        <span className="icon icon--circle-x bar__mark" aria-hidden="true" />
        <div role="alert" className="bar__refused">
          <strong className="bar__state">{t("couldntConvertTo", { format: formatShortName(target, t) })}</strong>
          <p id={ERROR_TEXT_ID} className="bar__res">
            <span>{withWholeDates(refusal.fact)}</span>
            <span>{withWholeDates(refusal.limit)}</span>
          </p>
        </div>
        <span className="bar__grow" />
        {onReadAsText && (
          <Tooltip label={waitFor ?? title}>
            <button type="button" data-focus="file" data-read-as-text="" aria-description={title} {...unlessWaiting(waitFor, onReadAsText)}>
              {t("allStrings")}
            </button>
          </Tooltip>
        )}
      </div>
      <div className="bar__row">
        <p className="bar__assure">{t("nothingWritten")}</p>
        <span className="bar__grow" />
        <TargetList
          targets={targets}
          target=""
          setTarget={onChoose}
          title={refusal.chooseTitle}
          quiet={t("chooseAnotherFormat")}
        />
      </div>
    </Bar>
  );
}
