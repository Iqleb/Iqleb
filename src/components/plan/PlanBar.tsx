import { invoke } from "@tauri-apps/api/core";
import { useContext, useMemo, type ReactNode } from "react";
import { planEnding } from "../../announcements";
import { COMMAND_OPEN_OUTPUT_PATH, COMMAND_REVEAL_OUTPUT_PATH } from "../../ipc.generated";
import { AnnounceContext } from "../../hooks/useAnnounce";
import { useT } from "../../hooks/useI18n";
import { useBinding } from "../../hooks/useKeymap";
import type { Message } from "../../messages";
import { usePointerGuard } from "../../motion";
import { folderOf } from "../../paths";
import { planName } from "../../plan";
import { place, type Saving } from "../../saving";
import type { SettingId, SettingValues } from "../../settingsRegistry";
import { showInFolderLabel } from "../../shownName";
import { durationText } from "../../state";
import { CutText } from "../controls/CutText";
import { Tooltip } from "../controls/Tooltip";
import { unlessWaiting } from "../controls/waiting";
import { Bar, ConvertingFace, PlanControl } from "../bar/ActionBar";
import { NoticeToken } from "../bar/NoticeToken";
import { SavedFolder } from "../bar/SavedFolder";
import type { SavingControl } from "../bar/SavingGroup";
import { latestOutcomes, tally, writingOnePdf, type PlanPhase } from "./model";
import { planLineParts } from "./planLine";
import { planChanges } from "./planChanges";

export function PlanBar(props: {
  name: string;
  phase: PlanPhase;
  count: number;
  skipped: number;
  ownSet: number;
  kept: number;
  bulk?: ReactNode;
  rows: readonly SettingId[];
  values: SettingValues;
  onResetSettings: () => void;
  settings: ReactNode;
  saving: Saving;
  savingControl?: SavingControl;
  title: string;
  waitFor?: string;
  onConvert: () => void;
  onCancel: () => void;
  onConvertRest: () => void;
  onRetryFailed: () => void;
  onChangeAgain: () => void;
  onReset: () => void;
  onError: (e: unknown) => void;
}) {
  const t = useT();
  const convert = useBinding("convert");
  const again = useBinding("convertAgain");
  const guard = usePointerGuard();
  const announce = useContext(AnnounceContext);
  const { phase } = props;
  const sum = tally(phase);
  const { lossy, changed } = useMemo(() => (phase.finished ? planChanges(phase, t) : { lossy: 0, changed: [] }), [phase, t]);

  if (!phase.started) {
    const parts = planLineParts(phase, props.saving, props.values, t);
    const notices: Message[] = [
      ...(props.skipped > 0
        ? [{ id: "plan-skipped", title: t("planNoticeSkipped", { count: props.skipped }), body: t("planNoticeSkippedBody"), tone: "note" as const }]
        : []),
      ...(props.ownSet > 0
        ? [{ id: "plan-own", title: t("planNoticeOwn", { count: props.ownSet }), body: t("planNoticeOwnBody"), tone: "note" as const }]
        : []),
      ...(props.kept > 0
        ? [{ id: "plan-kept", title: t("planNoticeKept", { count: props.kept }), body: t("planNoticeKeptBody"), tone: "note" as const }]
        : []),
      ...(phase.plan.truncated != null
        ? [
            {
              id: "plan-truncated",
              title: t("planNoticeTruncated", { count: phase.plan.truncated, shown: phase.plan.files.filter((file) => file.format).length, total: phase.plan.truncated }),
              tone: "loss" as const,
            },
          ]
        : []),
    ];
    const nothing = props.count === 0;
    const blocked = nothing || props.waitFor !== undefined;
    const nothingSaid = t(phase.plan.files.length === 0 ? "planNoFiles" : "planNothing");
    const blockedTitle = nothing ? nothingSaid : props.waitFor;
    return (
      <Bar face="ready">
        {props.bulk}
        <div className="bar__row">
          <PlanControl
            plan={{
              parts,
              place: [],
              title: props.title,
              label: props.title,
              saving: props.savingControl,
              name: planName(parts.slice(0, -1), props.rows.length > 0, t, { ...place(props.saving, null, t), saved: parts.at(-1)!.said }),
              from: props.name,
              to: t("planMixed"),
              rows: props.rows,
              set: props.rows.filter((id) => parts.some((part) => part.set && part.id === id)),
              onReset: props.onResetSettings,
              settings: props.settings,
            }}
          />
          <span className="bar__grow" />
          <span className="bar__acts">
            <NoticeToken notices={notices} />
            <Tooltip label={blockedTitle ?? ""} disabled={!blocked || !blockedTitle}>
              <button
                className="primary"
                type="button"
                data-focus="file"
                data-plan-convert=""
                onClick={nothing ? () => announce(nothingSaid) : blocked ? undefined : guard(props.onConvert)}
                aria-disabled={blocked || undefined}
                aria-description={blocked ? blockedTitle : undefined}
                {...convert}
              >
                {t("convertFiles", { count: props.count })}
              </button>
            </Tooltip>
          </span>
        </div>
        {nothing && (
          <div className="bar__row">
            <p className="bar__note" role="status">
              {nothingSaid}
            </p>
          </div>
        )}
      </Bar>
    );
  }

  if (!phase.finished) {
    return (
      <ConvertingFace
        operationId={phase.operationId ?? ""}
        percent={sum.total === 0 ? null : (sum.processed / sum.total) * 100}
        stageKey="plan"
        title={t("planConverting", { count: sum.total, done: sum.processed, total: sum.total })}
        progressName={t("progressAria", { name: props.name })}
        detail={null}
        note={t("planOriginals")}
        cancelRequested={phase.cancelRequested}
        cancelText={writingOnePdf(phase) ? undefined : t("cancelKeepsWritten")}
        onCancel={props.onCancel}
      />
    );
  }

  const stopped = sum.notStarted > 0;
  const failing = !stopped && sum.failed > 0;
  const { waitFor } = props;
  const next = stopped ? { label: t("planConvertRest"), run: props.onConvertRest } : failing ? { label: t("planRetryFailed"), run: props.onRetryFailed } : null;
  const { savedTo } = phase;
  const written = [...latestOutcomes(phase).values()].flatMap((outcome) => (outcome.ok && outcome.outputPath ? [outcome.outputPath] : []));
  const oneFolder = new Set(written.map(folderOf)).size === 1;
  const showFolder = () =>
    savedTo == null ? invoke(COMMAND_REVEAL_OUTPUT_PATH, { path: written[0] }) : invoke(COMMAND_OPEN_OUTPUT_PATH, { path: savedTo });
  const proof = [
    t("planWritten", { count: sum.written }),
    ...(sum.replaced > 0 ? [t("olderReplaced", { count: sum.replaced })] : []),
    ...(sum.failed > 0 ? [t("planFailed", { count: sum.failed })] : []),
    ...(stopped ? [t("planNotStarted", { count: sum.notStarted })] : []),
    ...(!stopped && props.skipped > 0 ? [t("planSkipped", { count: props.skipped })] : []),
    t("planOriginals"),
    ...(!stopped && sum.verified ? [t("planReadBack")] : []),
  ];
  const changeAgain = (
    <button className="ghost small" type="button" onClick={guard(props.onChangeAgain)} {...(stopped ? {} : again)}>
      {t("planChangeAgain")}
    </button>
  );
  return (
    <Bar face={stopped ? "stopped" : "done"}>
      {changed.length > 0 && (
        <div className="bar__row plan__changed">
          <NoticeToken notices={changed} done title={lossy > 0 ? t("planLossy", { count: lossy }) : undefined} />
        </div>
      )}
      <div className="bar__row">
        {!stopped && sum.total > 0 && (
          <span className={`icon icon--${failing ? "warning" : "circle-check"} bar__mark`} data-tone={failing ? "warning" : undefined} aria-hidden="true" />
        )}
        <p className="bar__state">{planEnding(phase, t)}</p>
        {sum.written > 0 && (
          <p className="bar__res">
            {savedTo !== undefined && (
              <span>
                {savedTo === null ? (
                  <CutText className="plan__saved" label={t("planSavedNext")}>
                    {t("planSavedNext")}
                  </CutText>
                ) : (
                  <>
                    {t("savedIn")} <SavedFolder folder={savedTo} />
                  </>
                )}
              </span>
            )}
            {phase.elapsedMs !== undefined && <span>{durationText(phase.elapsedMs, t)}</span>}
          </p>
        )}
        <span className="bar__acts">
          {(savedTo == null ? oneFolder : sum.written > 0) && (
            <button className="ghost small" type="button" onClick={() => void showFolder().catch(props.onError)}>
              {showInFolderLabel(t)}
            </button>
          )}
          {next ? (
            <Tooltip label={waitFor ?? ""} disabled={waitFor === undefined}>
              <button className="primary" type="button" data-focus="done" {...unlessWaiting(waitFor, guard(next.run))}>
                {next.label}
              </button>
            </Tooltip>
          ) : (
            <button className="primary" type="button" data-focus="done" onClick={props.onReset}>
              {t("convertAnother")}
            </button>
          )}
        </span>
      </div>
      <div className="bar__row">
        <p className="bar__proof">
          {proof.map((part) => (
            <span key={part}>{part}</span>
          ))}
        </p>
        <span className="bar__acts">
          {changeAgain}
          {failing && (
            <button className="ghost small" type="button" onClick={props.onReset}>
              {t("convertAnother")}
            </button>
          )}
        </span>
      </div>
    </Bar>
  );
}
