import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { useContext, useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { flushSync } from "react-dom";
import { copyText } from "../../clipboard";
import { reserveDockSpace } from "../../dockReserve";
import { timeLeftText } from "../../eta";
import { AnnounceContext } from "../../hooks/useAnnounce";
import { useT } from "../../hooks/useI18n";
import { InspectContext } from "../../hooks/useInspect";
import { KeymapContext, useBinding } from "../../hooks/useKeymap";
import { useTimeLeft } from "../../hooks/useTimeLeft";
import { capitalized, errorBody, errorTitle, toAppError } from "../../i18n";
import { matches } from "../../keymap";
import type { Message } from "../../messages";
import type { PlanPart } from "../../plan";
import { presetHolds, type SettingId } from "../../settingsRegistry";
import { COMMAND_OPEN_OUTPUT_PATH, COMMAND_REVEAL_OUTPUT_PATH, type AppError } from "../../ipc.generated";
import { usePointerGuard } from "../../motion";
import { folderOf } from "../../paths";
import { showInFolderLabel, showInFolderTitle } from "../../shownName";
import { durationText } from "../../state";
import { errorOffer } from "../../updateOffer";
import { ERROR_TEXT_ID, NEXT_FOCUS, RECOVERY_KINDS } from "./ErrorNotice";
import { CopyLabel } from "../controls/CopyLabel";
import { Tooltip } from "../controls/Tooltip";
import { UpdateOffer } from "../controls/UpdateOffer";
import { unlessWaiting } from "../controls/waiting";
import { AdjustPopover, type SavePreset } from "./AdjustPopover";
import { BetaBadge } from "./BetaBadge";
import { ChangedLine } from "./ChangedLine";
import { NoticeToken } from "./NoticeToken";
import { PlanLine } from "./PlanLine";
import { ProofRow, type Proof } from "./ProofRow";
import { SavedFolder } from "./SavedFolder";
import { SavingGroup, type SavingControl } from "./SavingGroup";
import { TargetList, type Target } from "./TargetList";

export const COPIED_MS = 1400;

type Face = "ready" | "question" | "converting" | "done" | "stopped" | "failed";

export function Bar({ face, children }: { face: Face; children: ReactNode }) {
  const t = useT();
  return (
    <div className="bar" role="group" aria-label={t("barLabel")} data-face={face} ref={reserveDockSpace}>
      {children}
    </div>
  );
}

function Failure({ error, id, state }: { error: AppError; id?: string; state?: string }) {
  const t = useT();
  return (
    <div id={id} role="alert" className="bar__failure">
      <strong className={state}>{errorTitle(t, error.kind, error.fields)}</strong>
      <p>{errorBody(t, error)}</p>
    </div>
  );
}

export function BarError({ error, onDismiss }: { error: AppError; onDismiss: () => void }) {
  const t = useT();
  const guard = usePointerGuard();
  return (
    <div className="bar__row">
      <span className="icon icon--circle-x bar__mark" aria-hidden="true" />
      <Failure error={error} id={ERROR_TEXT_ID} />
      <span className="bar__acts">
        <button type="button" className="ghost small" onClick={guard(onDismiss)}>
          {t("dismiss")}
        </button>
      </span>
    </div>
  );
}

export type Plan = {
  parts: readonly PlanPart[];
  place?: readonly PlanPart[];
  title?: string;
  saving?: SavingControl;
  name: string;
  from: string;
  to: string;
  label?: string;
  rows: readonly SettingId[];
  set: readonly SettingId[];
  more?: boolean;
  onReset: () => void;
  onSavePreset?: SavePreset;
  onAllSettings?: () => void;
  onOpenChange?: (open: boolean) => void;
  settings: ReactNode;
};

export function PlanControl({ plan }: { plan: Plan }) {
  const root = useRef<HTMLSpanElement>(null);
  const line = useRef<HTMLButtonElement>(null);
  const chord = useContext(KeymapContext).savePreset;
  const popover = useId();
  const [open, setOpen] = useState<"settings" | "naming" | null>(null);
  const canSave = presetHolds(plan.set) && !!plan.onSavePreset;
  const { onOpenChange } = plan;
  const shown = open !== null;
  useEffect(() => {
    if (!shown) return;
    onOpenChange?.(true);
    return () => onOpenChange?.(false);
  }, [shown, onOpenChange]);
  const close = () => {
    setOpen(null);
    const drawn = !line.current?.checkVisibility || line.current.checkVisibility();
    (drawn ? line.current : root.current?.closest(".bar")?.querySelector<HTMLElement>("button.primary"))?.focus();
  };
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || document.querySelector("dialog[open]")) return;
      if (open !== null) {
        if (e.key === "Escape") close();
        return;
      }
      if (!matches(e, chord)) return;
      e.preventDefault();
      if (canSave) setOpen("naming");
    };
    const onPointerDown = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(null);
    };
    window.addEventListener("keydown", onKeyDown);
    document.addEventListener("pointerdown", onPointerDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      document.removeEventListener("pointerdown", onPointerDown);
    };
  }, [open, chord, canSave]);
  return (
    <span className="plan" ref={root}>
      <PlanLine
        parts={plan.parts}
        place={plan.place}
        title={plan.title}
        name={plan.name}
        open={open !== null}
        controls={popover}
        onToggle={() => (open === null ? setOpen("settings") : close())}
        buttonRef={line}
      />
      {open !== null && (
        <AdjustPopover
          id={popover}
          from={plan.from}
          to={plan.to}
          label={plan.label}
          rows={plan.rows}
          set={plan.set}
          more={plan.more}
          naming={open === "naming"}
          onReset={plan.onReset}
          onClose={close}
          onSavePreset={plan.onSavePreset}
          onAllSettings={
            plan.onAllSettings &&
            (() => {
              setOpen(null);
              plan.onAllSettings?.();
            })
          }
          saving={plan.saving && <SavingGroup {...plan.saving} />}
        >
          {plan.settings}
        </AdjustPopover>
      )}
    </span>
  );
}

export function ReadyFace(props: {
  targets: Target[];
  target: string;
  setTarget: (target: string) => void;
  targetTitle?: string;
  plan?: Plan;
  estimate: string | null;
  notices?: readonly Message[];
  onNoticesOpen?: () => void;
  convertLabel: string;
  onConvert: () => void;
  blocked: boolean;
  blockedTitle?: string;
  busy?: boolean;
  describedBy?: string;
  note?: string;
  stopped?: boolean;
  refusal?: AppError | null;
}) {
  const t = useT();
  const binding = useBinding("convert");
  const guard = usePointerGuard();
  const inspecting = useContext(InspectContext)?.open;
  return (
    <Bar face={props.stopped ? "stopped" : "ready"}>
      <div className="bar__row">
        <TargetList key={`target-${inspecting}`} targets={props.targets} target={props.target} setTarget={props.setTarget} title={props.targetTitle} />
        {props.plan && <PlanControl plan={props.plan} />}
        <span className="bar__grow" />
        {props.estimate !== null && <span className="bar__estimate">{props.estimate}</span>}
        <span className="bar__acts">
          <NoticeToken key={`notices-${inspecting}`} notices={props.notices ?? []} onOpen={props.onNoticesOpen} />
          <Tooltip label={props.blockedTitle ?? ""} disabled={!props.blocked || !props.blockedTitle}>
            <button
              className="primary"
              type="button"
              data-focus={props.targets.some((option) => option.value === props.target) ? "file" : undefined}
              onClick={props.blocked ? undefined : guard(props.onConvert)}
              aria-disabled={props.blocked || undefined}
              aria-description={props.blocked ? props.blockedTitle : undefined}
              aria-busy={props.busy || undefined}
              aria-describedby={props.describedBy}
              {...binding}
            >
              {props.convertLabel}
            </button>
          </Tooltip>
        </span>
      </div>
      {props.refusal && (
        <div className="bar__row">
          <Failure error={props.refusal} />
        </div>
      )}
      {(props.stopped || props.note) && (
        <div className="bar__row">
          <p className="bar__note" role={props.note ? "status" : undefined}>
            {props.note ?? t("stoppedLine")}
          </p>
          {props.stopped && (
            <>
              <span className="bar__grow" />
              <AgainButton small onAgain={props.onConvert} waitFor={props.blocked ? (props.blockedTitle ?? "") : undefined} />
            </>
          )}
        </div>
      )}
    </Bar>
  );
}

export function ConvertingFace(props: {
  operationId: string;
  percent: number | null;
  stageKey: string;
  title: string;
  progressName: string;
  detail: string | null;
  note: string;
  saved?: boolean;
  cancelRequested: boolean;
  cancelText?: string;
  onCancel: () => void;
  children?: ReactNode;
}) {
  const t = useT();
  const binding = useBinding("cancel");
  const guard = usePointerGuard();
  const fill = useRef<HTMLDivElement>(null);
  const { left, bar } = useTimeLeft(props.operationId, props.percent, props.stageKey);
  const shown = bar === null ? null : Math.min(100, Math.round(bar));
  useLayoutEffect(() => {
    if (shown === null) fill.current?.style.removeProperty("inline-size");
    else fill.current?.style.setProperty("inline-size", `${shown}%`);
  }, [shown]);
  const announce = useContext(AnnounceContext);
  const step = shown === null || shown === 100 ? 0 : Math.floor(shown / 25) * 25;
  const said = useRef(step);
  useEffect(() => {
    if (step <= said.current) return;
    said.current = step;
    announce(t("percentShown", { percent: step }));
  }, [step, announce, t]);
  const figures = [shown === null ? null : t("percentShown", { percent: shown }), left === null ? null : timeLeftText(left, t)];
  const inert = props.saved || props.cancelRequested;
  const cancelText = props.saved ? props.note : (props.cancelText ?? t("cancelDescription"));
  return (
    <Bar face="converting">
      {props.children}
      <div className="bar__row">
        <span className="bar__state">{props.title}</span>
        <div
          className="progress__track bar__progress"
          role="progressbar"
          aria-label={props.progressName}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={shown ?? undefined}
        >
          <div ref={fill} className={`progress__fill${shown === null ? " progress__fill--indeterminate" : ""}`} />
        </div>
        <p className="bar__figures">{figures.filter((part) => part !== null).join(" · ")}</p>
        <Tooltip label={cancelText}>
          <button
            type="button"
            data-focus="progress"
            onClick={inert ? undefined : guard(props.onCancel)}
            onKeyDown={(event) => {
              if (event.repeat) event.preventDefault();
            }}
            aria-disabled={inert || undefined}
            aria-description={cancelText}
            {...binding}
          >
            {t(props.cancelRequested && !props.saved ? "cancelling" : "cancel")}
          </button>
        </Tooltip>
      </div>
      <div className="bar__row">
        {props.detail !== null && <span className="bar__plan">{props.detail}</span>}
        <span className="bar__assure">{props.detail === null ? capitalized(props.note, t.lang) : props.note}</span>
      </div>
    </Bar>
  );
}

export function AgainButton({ onAgain, waitFor, small }: { onAgain: () => void; waitFor?: string; small?: boolean }) {
  const t = useT();
  const guard = usePointerGuard();
  const again = useBinding("convertAgain");
  const explained = t("convertAgainTitle");
  return (
    <Tooltip label={waitFor ?? explained}>
      <button className={small ? "ghost small" : "ghost"} type="button" aria-description={explained} {...unlessWaiting(waitFor, guard(onAgain))} {...again}>
        {t("convertAgain")}
      </button>
    </Tooltip>
  );
}

export function DoneFace(props: {
  title: string;
  beta?: boolean;
  outputPath: string;
  sharedFolder?: string;
  elapsedMs?: number;
  onReset: () => void;
  onError: (e: unknown) => void;
  proof?: Proof;
  summary?: (version: string | null) => string;
  summaryTitle?: string;
  onAgain?: () => void;
  waitFor?: string;
  changed?: readonly Message[];
  children?: ReactNode;
}) {
  const t = useT();
  const guard = usePointerGuard();
  const [copied, setCopied] = useState(false);
  const [manual, setManual] = useState<string | null>(null);
  const manualId = useId();
  const [version, setVersion] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => {
    void Promise.resolve()
      .then(getVersion)
      .then(setVersion, () => undefined);
    return () => window.clearTimeout(timer.current);
  }, []);
  const { summary, proof } = props;
  const copy = () => {
    if (!summary) return;
    const text = summary(version);
    void copyText(text).then((written) => {
      setManual(written ? null : text);
      if (!written) return;
      setCopied(true);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setCopied(false), COPIED_MS);
    });
  };
  const actions = (
    <span className="bar__acts">
      {summary && (
        <>
          <Tooltip label={props.summaryTitle ?? ""} disabled={!props.summaryTitle}>
            <button className="ghost small" type="button" data-copy="" aria-description={props.summaryTitle} onClick={copy}>
              <span className="icon icon--copy" aria-hidden="true" />
              <CopyLabel copied={copied}>{t("copySummary")}</CopyLabel>
            </button>
          </Tooltip>
          <span className="visually-hidden" role="status" data-copied="">
            {copied ? t("copied") : ""}
          </span>
        </>
      )}
      {props.onAgain && <AgainButton small onAgain={props.onAgain} waitFor={props.waitFor} />}
      <button className="ghost small" type="button" onClick={props.onReset}>
        {t("convertAnother")}
      </button>
    </span>
  );
  const folder = props.sharedFolder ?? folderOf(props.outputPath);
  const revealTitle = showInFolderTitle(props.outputPath, t);
  const run = (command: string) => () => void invoke(command, { path: props.outputPath }).catch(props.onError);
  return (
    <Bar face="done">
      <ChangedLine changed={props.changed ?? []} />
      {props.children}
      {manual !== null && (
        <div className="bar__row">
          <div className="bar__manual">
            <span id={manualId} role="alert">
              {t("copyManual")}
            </span>
            <textarea aria-labelledby={manualId} readOnly rows={manual.split("\n").length} value={manual} autoFocus onFocus={(event) => event.currentTarget.select()} />
          </div>
        </div>
      )}
      <div className="bar__row">
        <span className="icon icon--circle-check bar__mark" aria-hidden="true" />
        <p className="bar__state">{props.title}</p>
        {props.beta && <BetaBadge />}
        <p className="bar__res">
          <span>
            {t("savedIn")} <SavedFolder folder={folder} />
          </span>
          {props.elapsedMs !== undefined && <span>{durationText(props.elapsedMs, t)}</span>}
        </p>
        <span className="bar__acts">
          {props.sharedFolder === undefined && (
            <button type="button" onClick={guard(run(COMMAND_OPEN_OUTPUT_PATH))}>
              {t("open")}
            </button>
          )}
          <Tooltip label={revealTitle}>
            <button
              className="primary"
              type="button"
              data-focus="done"
              aria-description={revealTitle}
              onClick={guard(run(COMMAND_REVEAL_OUTPUT_PATH))}
            >
              <span className="icon icon--folder-open" aria-hidden="true" />
              {showInFolderLabel(t)}
            </button>
          </Tooltip>
        </span>
      </div>
      {proof ? <ProofRow proof={proof}>{actions}</ProofRow> : <div className="bar__row">{actions}</div>}
    </Bar>
  );
}

export function FailedFace({
  error,
  tried = true,
  waitFor,
  onRetry,
  onDismiss,
  notices = [],
  onNoticesOpen,
  onChooseFolder,
}: {
  error: AppError;
  tried?: boolean;
  waitFor?: string;
  onRetry: () => void;
  onDismiss?: () => void;
  notices?: readonly Message[];
  onNoticesOpen?: () => void;
  onChooseFolder?: (onFailed: (failed: boolean) => void) => void;
}) {
  const t = useT();
  const [said, setSaid] = useState("");
  const inspecting = useContext(InspectContext)?.open;
  const retry = RECOVERY_KINDS.retry.includes(error.kind);
  const again = useBinding("convertAgain");
  const kept = error.fields?.publishedPath;
  const dismiss = (close: () => void) => () => {
    flushSync(close);
    NEXT_FOCUS.map((selector) => document.querySelector<HTMLElement>(selector)).find(Boolean)?.focus();
  };
  return (
    <Bar face="failed">
      <div className="bar__row">
        <span className="icon icon--circle-x bar__mark" aria-hidden="true" />
        <Failure error={error} id={ERROR_TEXT_ID} state="bar__state" />
        <span className="bar__acts">
          <NoticeToken key={String(inspecting)} notices={notices} onOpen={onNoticesOpen} />
          {kept && (
            <button type="button" onClick={() => void invoke(COMMAND_REVEAL_OUTPUT_PATH, { path: kept }).catch((e) => setSaid(errorBody(t, toAppError(e))))}>
              <span className="icon icon--folder-open" aria-hidden="true" />
              {showInFolderLabel(t)}
            </button>
          )}
          {(retry || kept) && (
            <Tooltip label={waitFor ?? ""} disabled={waitFor === undefined}>
              <button type="button" className={retry ? undefined : "ghost"} data-focus={retry ? "file" : undefined} {...unlessWaiting(waitFor, onRetry)} {...again}>
                {t(retry ? "tryAgain" : "convertAgain")}
              </button>
            </Tooltip>
          )}
          {onChooseFolder && (
            <button type="button" data-focus={retry ? undefined : "file"} onClick={() => onChooseFolder((failed) => setSaid(failed ? t("saveToFailed") : ""))}>
              {t("saveToChoose")}
            </button>
          )}
          <UpdateOffer offer={errorOffer(error)} />
          {onDismiss && (
            <button type="button" className="ghost" data-focus={retry || onChooseFolder ? undefined : "file"} onClick={dismiss(onDismiss)}>
              {t("dismiss")}
            </button>
          )}
        </span>
      </div>
      {onDismiss && tried && (
        <div className="bar__row">
          <p className="bar__assure" data-kept={kept ? "" : undefined}>
            {!said && (kept ? t("keptAfterCheck", { folder: folderOf(kept) }) : t("nothingWritten"))}
            {(onChooseFolder || kept) && <span role="status">{said}</span>}
          </p>
        </div>
      )}
    </Bar>
  );
}
