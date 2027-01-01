import { useContext, useEffect, useMemo, useRef, useState } from "react";
import { formatShortName, isImageTarget } from "../../formats";
import { AnnounceContext } from "../../hooks/useAnnounce";
import { useT } from "../../hooks/useI18n";
import { displayName } from "../../names";
import { FOLDER_REFUSALS } from "../../hooks/usePlannedOutput";
import type { AppError } from "../../ipc.generated";
import type { Saving } from "../../saving";
import { phaseName } from "../../sessions/conversions";
import { resetSettings, setByHand, type SettingValues } from "../../settingsRegistry";
import { planOffer } from "../../updateOffer";
import { UpdateOffer } from "../controls/UpdateOffer";
import { DIALECT_FORMATS, formatBytes } from "../../state";
import { AdvancedOptions } from "../options/AdvancedOptions";
import { AudioOptions } from "../options/AudioOptions";
import { ImageOptions } from "../options/ImageOptions";
import { StripMetadataField } from "../options/StripMetadataField";
import { PdfOptions } from "../options/PdfOptions";
import { RouteDefaultsContext } from "../options/SettingRow";
import { TextOptions } from "../options/TextOptions";
import { FailedFace } from "../bar/ActionBar";
import { chooseFolder } from "../bar/SaveToSelect";
import { StageCaption } from "../stage/StageCaption";
import { StageHeader } from "../stage/StageHeader";
import {
  OPENS_ALONE_UP_TO,
  OTHER_FILES,
  audioControlsIn,
  failures as failuresOf,
  fileCount,
  leftOut,
  offersEveryFrame,
  offersKeep,
  offersOnePdf,
  pictureInputs,
  planKinds,
  readyRun,
  planSettingIds,
  settingsTitle,
  skippedGroups,
  tally,
  toSend,
  SKIP,
  type Fix,
  type PlanPhase,
} from "./model";
import { BulkRow } from "./BulkRow";
import { FailedFiles } from "./FailedFiles";
import { PlanBar } from "./PlanBar";
import { PlanSwitch } from "./PlanSwitch";
import { PlanTable, kindName } from "./PlanTable";

export function FolderPlan(props: {
  phase: PlanPhase;
  values: SettingValues;
  setCodec: (next: string) => void;
  setZstdLevel: (next: string) => void;
  setRowGroupSize: (next: string) => void;
  setImage: (next: SettingValues["image"]) => void;
  setPdf: (next: SettingValues["pdf"]) => void;
  setAudio: (next: SettingValues["audio"]) => void;
  applyDialect: (next: SettingValues["dialect"]) => void;
  saving: Saving;
  setSaving: (next: Saving) => void;
  waitFor?: string;
  onKind: (format: string, target: string) => void;
  onFile: (path: string, target: string | null) => void;
  onFiles: (paths: readonly string[], target: string | null) => void;
  onKeep: (keep: boolean) => void;
  onOnePdf: (combine: boolean) => void;
  onEveryFrame: (everyFrame: boolean) => void;
  onOpenAlone: (path: string) => void;
  onConvert: () => void;
  onCancel: () => void;
  onConvertRest: () => void;
  onRetry: (paths?: readonly string[]) => void;
  onSaveRunIn: (folder: string) => void;
  onChooseAnother: () => void;
  onChangeAgain: () => void;
  onReset: () => void;
  onError: (e: unknown) => void;
  error?: AppError | null;
  onDismissError: () => void;
}) {
  const t = useT();
  const announce = useContext(AnnounceContext);
  const { phase, values } = props;
  const kinds = useMemo(() => planKinds(phase.plan), [phase.plan]);
  const skipped = useMemo(() => skippedGroups(phase.plan), [phase.plan]);
  const opensAlone = (): ReadonlySet<string> =>
    kinds.length === 1 && kinds[0].files.length <= OPENS_ALONE_UP_TO ? new Set([kinds[0].format]) : new Set();
  const [open, setOpen] = useState(opensAlone);
  const [openedPlan, setOpenedPlan] = useState(phase.plan);
  const [openedFailing, setOpenedFailing] = useState("");
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  if (openedPlan !== phase.plan) {
    setOpenedPlan(phase.plan);
    setOpen(opensAlone());
    setOpenedFailing("");
    setTicked(new Set());
  }
  if (phase.started && ticked.size > 0) setTicked(new Set());
  const root = useRef<HTMLElement>(null);
  const [focusFile, setFocusFile] = useState<string | null>(null);
  const failures = phase.finished ? failuresOf(phase) : [];
  const failingKey = [...new Set(failures.map((failure) => failure.file.format ?? ""))].join("\0");
  if (openedFailing !== failingKey) {
    setOpenedFailing(failingKey);
    if (failingKey !== "") setOpen((current) => new Set([...current, ...failingKey.split("\0")]));
  }
  useEffect(() => {
    if (focusFile === null || phase.started) return;
    setFocusFile(null);
    [...(root.current?.querySelectorAll<HTMLSelectElement>("select[data-path]") ?? [])].find((select) => select.dataset.path === focusFile)?.focus();
  }, [focusFile, phase.started]);

  const run = phase.started ? { items: [...phase.items], kept: [] } : readyRun(phase);
  const items = run.items;
  const files = phase.plan.files.length;
  const sending = toSend(run);
  const count = fileCount(phase, sending);
  const out = leftOut(phase, items) + tally(phase).skipped;
  const unreadable = skipped.reduce((total, group) => total + group.files.length, 0);
  const ownSet = Object.keys(phase.files).length;
  const name = phase.root === null ? t("planFiles", { count: files }) : displayName(phaseName(phase));
  const saveTo = props.saving.saveTo;
  const switches = (
    <>
      {offersKeep(phase, saveTo) && (
        <PlanSwitch label={t("planKeepSubfolders")} help={t("planKeepSubfoldersHelp")} checked={phase.keep} onChange={props.onKeep} />
      )}
      {offersOnePdf(phase) && <PlanSwitch label={t("planOnePdf")} help={t("planOnePdfHelp")} checked={phase.combine} onChange={props.onOnePdf} />}
      {offersEveryFrame(phase) && (
        <PlanSwitch label={t("allFramesInPdf")} help={t("planEveryFrameHelp")} checked={phase.everyFrame} onChange={props.onEveryFrame} />
      )}
    </>
  );
  const bytes = phase.plan.files.reduce((total, file) => total + file.bytes, 0);
  const every = [...kinds.map((kind) => kind.format), ...(skipped.some((group) => group.id === OTHER_FILES) ? [OTHER_FILES] : [])];
  const tick = (paths: readonly string[], on: boolean) =>
    setTicked((current) => {
      const next = new Set(current);
      for (const path of paths) {
        if (on) next.add(path);
        else next.delete(path);
      }
      return next;
    });
  const clear = () => {
    setTicked(new Set());
    root.current?.querySelector<HTMLInputElement>("[data-select-all]")?.focus();
  };
  const fix = (how: Fix, path: string) => {
    if (how === "retry") return props.onRetry([path]);
    if (how === "alone") return props.onOpenAlone(path);
    const format = phase.plan.files.find((file) => file.path === path)?.format;
    if (format) setOpen((current) => new Set([...current, format]));
    setFocusFile(path);
    props.onChooseAnother();
  };
  const chooseKind = (format: string, target: string) => {
    props.onKind(format, target);
    const kind = kinds.find((each) => each.format === format);
    if (!kind) return;
    const said = { kind: kindName(kind, t), format: formatShortName(target, t) };
    announce(t(target === SKIP ? "planSaidKindSkipped" : "planSaidKind", said));
  };
  const refused = props.error && FOLDER_REFUSALS.includes(props.error.kind) ? props.error : null;
  const toggle = (id: string) =>
    setOpen((current) => {
      const next = new Set(current);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const targets = sending.map((item) => item.to);
  const rows = planSettingIds(sending, phase.plan, values.codec);
  const resetByHand = () => {
    const next = resetSettings(setByHand(rows, values), values);
    if (next.codec !== values.codec) props.setCodec(next.codec);
    if (next.zstdLevel !== values.zstdLevel) props.setZstdLevel(next.zstdLevel);
    if (next.rowGroupSize !== values.rowGroupSize) props.setRowGroupSize(next.rowGroupSize);
    if (next.image !== values.image) props.setImage(next.image);
    if (next.pdf !== values.pdf) props.setPdf(next.pdf);
    if (next.audio !== values.audio) props.setAudio(next.audio);
    if (next.dialect !== values.dialect) props.applyDialect(next.dialect);
  };
  const imageTargets = targets.filter(isImageTarget);
  const dialectInput = phase.plan.files.some((file) => file.format && DIALECT_FORMATS.includes(file.format));
  const defaults = {
    columnTypes: values.textByDefault ? "typesEveryText" : "typesDetected",
    pageSize: pictureInputs(phase).length > 0 ? "pdfPageSizeOriginal" : "pdfPageSizeA4",
  } as const;
  const settings = (
    <RouteDefaultsContext.Provider value={defaults}>
      {rows.includes("encoding") && (
        <TextOptions dialect={values.dialect} apply={props.applyDialect} encodingOnly={!dialectInput} />
      )}
      {rows.includes("codec") && (
        <AdvancedOptions
          codec={values.codec}
          setCodec={props.setCodec}
          zstdLevel={values.zstdLevel}
          setZstdLevel={props.setZstdLevel}
          rowGroupSize={values.rowGroupSize}
          setRowGroupSize={props.setRowGroupSize}
        />
      )}
      {imageTargets.length > 0 && (
        <ImageOptions
          target={imageTargets}
          options={values.image}
          setOptions={props.setImage}
        />
      )}
      {rows.includes("stripMetadata") && <StripMetadataField options={values.image} setOptions={props.setImage} />}
      {rows.includes("pageSize") && (
        <PdfOptions
          options={values.pdf}
          setOptions={props.setPdf}
          tables={rows.includes("orientation")}
          pictures={pictureInputs(phase).length > 0}
        />
      )}
      {audioControlsIn(targets).length > 0 && (
        <AudioOptions
          controls={audioControlsIn(targets)}
          options={values.audio}
          setOptions={props.setAudio}
        />
      )}
    </RouteDefaultsContext.Provider>
  );

  const facts = [
    t(phase.root === null ? "planSelectionFact" : "planFolder"),
    t("planFiles", { count: files }),
    formatBytes(bytes, t.lang),
    ...(phase.finished ? [] : [t("planToConvert", { count }), ...(sending.length === count ? [] : [t("planResults", { count: sending.length })])]),
    ...(out > 0 ? [t("planSkipped", { count: out })] : []),
  ];

  return (
    <section ref={root} className="panel filestage">
      <StageHeader
        name={name}
        icon="folder"
        facts={facts}
        tools={{
          removable: !phase.started || phase.finished,
          extra: [
            { id: "plan-show", label: t("planShowEvery"), run: () => setOpen(new Set(every)) },
            { id: "plan-hide", label: t("planHideEvery"), run: () => setOpen(new Set()) },
          ],
        }}
      />
      {failures.length > 0 && <FailedFiles phase={phase} failures={failures} waitFor={props.waitFor} onFix={fix} />}
      {files > 0 && (
        <PlanTable
          name={name}
          phase={phase}
          kinds={kinds}
          skipped={skipped}
          open={open}
          onToggle={toggle}
          onKind={chooseKind}
          onFile={props.onFile}
          onOpenAlone={props.onOpenAlone}
          onError={props.onError}
          ticked={ticked}
          onTick={tick}
        />
      )}
      {(!phase.started || phase.finished) && <UpdateOffer offer={planOffer(phase.plan.files)} className="plan__offer small" />}
      {!phase.started && files > 0 && <StageCaption items={[t("planCaptionReady"), t("planCaptionNothing")]} />}
      {refused ? (
        <FailedFace
          error={refused}
          onRetry={phase.finished ? () => props.onRetry() : props.onConvert}
          onDismiss={props.onDismissError}
          onChooseFolder={(onFailed) =>
            chooseFolder(
              props.saving,
              (next) => {
                props.setSaving(next);
                if (next.saveTo !== null) props.onSaveRunIn(next.saveTo);
                props.onDismissError();
              },
              onFailed,
            )
          }
        />
      ) : (
      <PlanBar
        name={name}
        phase={phase}
        count={count}
        skipped={phase.started ? out : unreadable}
        ownSet={ownSet}
        kept={run.kept.length}
        bulk={ticked.size > 0 && <BulkRow kinds={kinds} ticked={ticked} onFiles={props.onFiles} onClear={clear} />}
        rows={rows}
        values={values}
        onResetSettings={resetByHand}
        settings={settings}
        saving={props.saving}
        savingControl={{ saving: props.saving, planned: null, onChange: props.setSaving, extra: switches }}
        title={t(settingsTitle(phase))}
        onError={props.onError}
        waitFor={props.waitFor}
        onConvert={props.onConvert}
        onCancel={props.onCancel}
        onConvertRest={props.onConvertRest}
        onRetryFailed={() => props.onRetry()}
        onChangeAgain={props.onChangeAgain}
        onReset={props.onReset}
      />
      )}
    </section>
  );
}
