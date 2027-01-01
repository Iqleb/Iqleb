import type { RowQuestion } from "../../hooks/useRowQuestion";
import { useBinding } from "../../hooks/useKeymap";
import { useT } from "../../hooks/useI18n";
import { usePointerGuard } from "../../motion";
import { formatNumber } from "../../numbers";
import { Bar, ConvertingFace } from "./ActionBar";
import { TargetList, type Target } from "./TargetList";

export type RowAnswers = { onContinue: () => void; onColumn: () => void; onCancel: () => void };

export function RowQuestionFace({ question, answers, targets, onChoose }: {
  question: RowQuestion;
  answers: RowAnswers;
  targets: Target[];
  onChoose: (target: string) => void;
}) {
  const t = useT();
  if (question.status === "counting")
    return (
      <ConvertingFace
        operationId={question.operationId}
        percent={question.percent}
        stageKey="rows"
        title={t("countingRows")}
        progressName={t("countingRows")}
        detail={question.rows > 0 ? t("readingRow", { row: question.rows }) : null}
        note={t("countingRowsNote")}
        cancelRequested={false}
        cancelText={t("countingRowsCancel")}
        onCancel={answers.onCancel}
      />
    );
  return <AskedFace question={question} answers={answers} targets={targets} onChoose={onChoose} />;
}

function AskedFace({ question, answers, targets, onChoose }: {
  question: Extract<RowQuestion, { status: "asked" }>;
  answers: RowAnswers;
  targets: Target[];
  onChoose: (target: string) => void;
}) {
  const t = useT();
  const guard = usePointerGuard();
  const cancel = useBinding("cancel");
  const { rows, atLeast, sheets } = question;
  return (
    <Bar face="question">
      <div className="bar__row">
        <div role="alert" className="bar__refused">
          <strong className="bar__state">{t("noticeExcelRowsTitle")}</strong>
          <p className="bar__res">
            <span>{atLeast ? t("refusedAtLeastRows", { rows: formatNumber(t.lang, rows) }) : t("rowCount", { count: rows })}</span>
            <span>{t("sheetHoldsRows")}</span>
            {sheets !== null && <span>{t("splitFits", { count: sheets })}</span>}
          </p>
        </div>
      </div>
      <div className="bar__row">
        <p className="bar__assure">{t("splitNothingYet")}</p>
        <span className="bar__grow" />
        <span className="bar__acts">
          <button type="button" className="ghost" onClick={guard(answers.onCancel)} {...cancel}>
            {t("cancel")}
          </button>
          <TargetList targets={targets} target="" setTarget={onChoose} title={t("chooseFormatRows")} quiet={t("chooseAnotherFormat")} />
          {sheets !== null && (
            <>
              <button type="button" onClick={guard(answers.onColumn)}>
                {t("splitByColumn")}
              </button>
              <button type="button" className="primary" data-focus="file" onClick={guard(answers.onContinue)}>
                {t("splitContinue")}
              </button>
            </>
          )}
        </span>
      </div>
    </Bar>
  );
}
