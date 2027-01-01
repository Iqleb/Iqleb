import { memo, useId } from "react";
import { formatShortName } from "../../formats";
import { useT } from "../../hooks/useI18n";
import { errorBody, type TKey, type Translator } from "../../i18n";
import { lossesFirst } from "../../beforeConvert";
import { backgroundFacts, batchRowMessages, failureMessage } from "../../messages";
import { usePointerGuard } from "../../motion";
import { folderOf } from "../../paths";
import { shownName } from "../../shownName";
import { baseName, formatBytes, fanoutRows, holdsTables, type BatchRow, type BatchRowStatus, type Phase } from "../../state";
import { NoticeList } from "../bar/NoticeList";
import { Facts } from "../bar/Notices";
import { Bar, ConvertingFace } from "../bar/ActionBar";
import { SavedFolder } from "../bar/SavedFolder";
import { StageCaption } from "./StageCaption";
import { StageHeader } from "./StageHeader";
import { WINDOW_FROM, WindowedRows, rowIndex } from "./WindowedRows";
import { WrittenFile } from "./WrittenFile";

export type FanoutPhase = Extract<Phase, { name: "sheets" | "frames" }>;

type Words = { column: TKey; converted: TKey; placed: TKey };

const SHEETS: Words = { column: "sheet", converted: "sheetsConverted", placed: "sheetsSubtitle" };
const TABLES: Words = { column: "table", converted: "tablesConverted", placed: "tablesSubtitle" };
const FRAMES: Words = { column: "colFrame", converted: "framesConverted", placed: "framesSubtitle" };
const SLIDES: Words = { column: "colSlide", converted: "slidesConverted", placed: "slidesSubtitle" };
const MEMBERS: Words = { column: "colFont", converted: "membersConverted", placed: "membersSubtitle" };

function wordsFor(phase: FanoutPhase): Words {
  if (phase.name === "sheets") return holdsTables(phase.info.format) ? TABLES : SHEETS;
  return phase.members ? MEMBERS : phase.slides ? SLIDES : FRAMES;
}

export function fanoutTitle(phase: FanoutPhase, t: Translator): string {
  const rows = fanoutRows(phase);
  const total = rows.filter((row) => row.status !== "skipped").length || rows.length;
  return t(wordsFor(phase).converted, { count: total, done: rows.filter((row) => row.status === "done").length, total });
}

const hasOutput = (row: BatchRow) => row.status === "done" && !!row.outputPath;

function Problem({ row }: { row: BatchRow }) {
  const t = useT();
  if (row.status === "converting") return <span className="plan__status">{t("rowStatusConverting")}</span>;
  if (row.status === "cancelled") return <span className="plan__status">{t("batchRowCancelled")}</span>;
  const { title, body } =
    row.status === "skipped"
      ? { title: t("rowStatusSkipped"), body: row.error && errorBody(t, row.error) }
      : row.error
        ? failureMessage(row.error, t)
        : { title: t("statusFailed"), body: null };
  return (
    <div className="plan__problem">
      <span className="plan__status" data-tone={row.status === "failed" ? "danger" : undefined}>
        {title}
      </span>
      {body && <span className="plan__why">{body}</span>}
    </div>
  );
}

type RowProps = { row: BatchRow; ariaRowIndex?: number; onError: (e: unknown) => void };

function sameRow(a: RowProps, b: RowProps): boolean {
  if (a.onError !== b.onError || a.ariaRowIndex !== b.ariaRowIndex) return false;
  const keys = Object.keys(a.row) as (keyof BatchRow)[];
  return keys.length === Object.keys(b.row).length && keys.every((key) => a.row[key] === b.row[key]);
}

const FanoutRow = memo(function FanoutRow({ row, ariaRowIndex, onError }: RowProps) {
  const t = useT();
  const nameId = useId();
  const messages = lossesFirst(batchRowMessages(row.noteDetails, row.document?.diagnostics, t, row.input, row.outputPath ?? ""));
  return (
    <tr className="fanout__row" data-status={row.status} aria-rowindex={ariaRowIndex}>
      <th scope="row">
        <span className="fanout__name" id={nameId}>
          {shownName(row.input, t, false)}
        </span>
      </th>
      <td>
        <div className="fanout__result">
          {hasOutput(row) ? (
            <WrittenFile path={row.outputPath!} bytes={row.outputBytes} pages={row.document?.pages} nameId={nameId} onError={onError} />
          ) : (
            <Problem row={row} />
          )}
          {messages.length > 0 && <NoticeList notices={messages} act={(run) => run()} />}
          <Facts facts={backgroundFacts(row.notes, row.noteDetails, t)} />
        </div>
      </td>
    </tr>
  );
}, sameRow);

export function FanoutRun(props: {
  phase: FanoutPhase;
  onCancel: () => void;
  onReset: () => void;
  onError: (e: unknown) => void;
}) {
  const t = useT();
  const { phase } = props;
  const { info } = phase;
  const words = wordsFor(phase);
  const name = shownName(phase.path, t);
  const rows = fanoutRows(phase);
  const count = (status: BatchRowStatus) => rows.filter((row) => row.status === status).length;
  const total = rows.length;
  const written = rows.find(hasOutput)?.outputPath;
  const nextToSource = written ? folderOf(written) === folderOf(phase.path) : !phase.finished && phase.saveTo === null;
  const windowed = total > WINDOW_FROM;
  const removes = phase.name === "frames" && (phase.slides || phase.members) && !phase.keepPartial;

  return (
    <section className="panel filestage" aria-label={name}>
      <StageHeader
        name={name}
        family={info.family}
        facts={[formatShortName(info.format, t), ...(info.fileBytes === null ? [] : [formatBytes(info.fileBytes, t.lang)])]}
        tools={{
          copyName: baseName(phase.path),
          removable: phase.finished,
          open: phase.finished ? { path: phase.path, role: "source" } : null,
          onError: props.onError,
        }}
      />
      <div className="plan__table fanout">
        <table aria-label={name} aria-rowcount={windowed ? total + 1 : undefined}>
          <thead>
            <tr>
              <th scope="col">{t(words.column)}</th>
              <th scope="col">{t("planColResult")}</th>
            </tr>
          </thead>
          <WindowedRows
            total={total}
            focusable={(index) => hasOutput(rows[index])}
            renderRow={(index, shownInWindow) => (
              <FanoutRow
                key={`${index}:${rows[index].input}`}
                row={rows[index]}
                ariaRowIndex={shownInWindow ? rowIndex(index) : undefined}
                onError={props.onError}
              />
            )}
          />
        </table>
      </div>
      <StageCaption items={nextToSource ? [t(words.placed)] : []} />
      {phase.finished ? (
        <FinishedBar
          title={fanoutTitle(phase, t)}
          done={count("done")}
          replaced={phase.results.filter((outcome) => outcome.replaced).length}
          failed={count("failed")}
          cancelled={count("cancelled")}
          skipped={count("skipped")}
          readBack={!!written && phase.results.every((outcome) => !outcome.ok || outcome.verification != null)}
          folder={written ? folderOf(written) : null}
          onReset={props.onReset}
        />
      ) : (
        <ConvertingFace
          operationId={phase.operationId}
          percent={total === 0 ? null : ((total - count("converting")) / total) * 100}
          stageKey={phase.name}
          title={t("converting")}
          progressName={t("progressAria", { name })}
          detail={t("queueCount", { done: total - count("converting"), total })}
          note={t("proofOriginal")}
          cancelRequested={phase.cancelRequested}
          cancelText={t(removes ? "cancelRemovesWritten" : "cancelKeepsWritten")}
          onCancel={props.onCancel}
        />
      )}
    </section>
  );
}

function FinishedBar(props: {
  title: string;
  done: number;
  replaced: number;
  failed: number;
  cancelled: number;
  skipped: number;
  readBack: boolean;
  folder: string | null;
  onReset: () => void;
}) {
  const t = useT();
  const guard = usePointerGuard();
  const face = props.cancelled > 0 ? "stopped" : props.done === 0 ? "failed" : "done";
  const mark = face === "failed" ? "circle-x" : props.failed > 0 ? "warning" : "circle-check";
  const proof = [
    ...(face === "stopped" ? [t("statusStopped")] : []),
    ...(props.done > 0 ? [t("planWritten", { count: props.done })] : []),
    ...(props.replaced > 0 ? [t("olderReplaced", { count: props.replaced })] : []),
    ...(props.failed > 0 ? [t("failedSuffix", { count: props.failed })] : []),
    ...(props.cancelled > 0 ? [t("cancelledSuffix", { count: props.cancelled })] : []),
    ...(props.skipped > 0 ? [t("skippedSuffix", { count: props.skipped })] : []),
    t("proofOriginal"),
    ...(props.readBack ? [t("planReadBack")] : []),
  ];
  return (
    <Bar face={face}>
      <div className="bar__row">
        {face !== "stopped" && (
          <span className={`icon icon--${mark} bar__mark`} data-tone={mark === "warning" ? "warning" : undefined} aria-hidden="true" />
        )}
        <p className="bar__state">{props.title}</p>
        {props.folder !== null && (
          <p className="bar__res">
            <span>
              {t("savedIn")} <SavedFolder folder={props.folder} />
            </span>
          </p>
        )}
        <span className="bar__acts">
          <button className="primary" type="button" data-focus="done" onClick={guard(props.onReset)}>
            {t("convertAnother")}
          </button>
        </span>
      </div>
      <div className="bar__row">
        <p className="bar__proof">
          {proof.map((part) => (
            <span key={part}>{part}</span>
          ))}
        </p>
      </div>
    </Bar>
  );
}
