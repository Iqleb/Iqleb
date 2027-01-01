import { useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { beforeConvert, lossesFirst, scansLeftOut, whatChanged } from "../../beforeConvert";
import { metaItems } from "../../stageFacts";
import { stageMarks } from "../../stageMarks";
import { InspectContext, OutlineMarkContext } from "../../hooks/useInspect";
import { GUESSED_INPUTS, allTextFor, type ColumnTypesDefault } from "../../columnTypes";
import { estimateSeconds, estimateText } from "../../estimate";
import { AnnounceContext, useAnnounce } from "../../hooks/useAnnounce";
import { BetaNoticeContext } from "../../hooks/useBetaNotice";
import type { RowQuestion } from "../../hooks/useRowQuestion";
import type { SplitPlanState } from "../../hooks/useSplitPlan";
import { canSplit, type Split } from "../../split";
import { useIconFits } from "../../hooks/useIconFits";
import { useT } from "../../hooks/useI18n";
import { PDF_ESTIMATE_MAX_BYTES, usePdfPageEstimate } from "../../hooks/usePdfPageEstimate";
import { usePdfPagePlan } from "../../hooks/usePdfPagePlan";
import {
  audioControlsFor,
  betaRoutesFor,
  familyOf,
  formatShortName,
  isBetaRoute,
  isFixedWidthFormat,
  isAudioTarget,
  iconRefusals,
  isImageTarget,
  needsAudioChoice,
  printsTable,
  targetsFor,
  withoutRefusedIcons,
} from "../../formats";
import type { AppError, ReadAs, VideoPlan as VideoPlanValue } from "../../ipc.generated";
import { errorTitle, isCancellation } from "../../i18n";
import { copySummary } from "../../copySummary";
import { displayName } from "../../names";
import { shownName } from "../../shownName";
import {
  backgroundFacts,
  columnFlags,
  dataMessages,
  framesNeedOption,
  framesOptionKey,
  membersNeedOption,
  slidesNeedOption,
  unexplainedNotes,
  type Message,
} from "../../messages";
import {
  ALL_SHEETS,
  DEFAULT_AUDIO_OPTIONS,
  CAPTION_FORMATS,
  DIALECT_FORMATS,
  HTML_TABLES,
  audioArgs,
  clockText,
  formatBytes,
  holdsTables,
  sizeChange,
  type AudioOptions as AudioOptionsValue,
  type Dialect,
  type ImageOptions as ImageOptionsValue,
  type PdfOptions as PdfOptionsValue,
  type Phase,
  baseName,
} from "../../state";
import { AdvancedOptions } from "../options/AdvancedOptions";
import { AudioOptions } from "../options/AudioOptions";
import type { SavePreset } from "../bar/AdjustPopover";
import { BarError, ConvertingFace, DoneFace, FailedFace, ReadyFace } from "../bar/ActionBar";
import { RowQuestionFace, type RowAnswers } from "../bar/RowQuestion";
import { ExcelRefusalFace, excelRefusal } from "../bar/ExcelRefusal";
import { NOTICE_TOKEN_ID } from "../bar/NoticeToken";
import { IconRefusals } from "./IconRefusals";
import { InspectPanel } from "../inspect/InspectPanel";
import { ColumnsOutline, Outline, PictureOutline, isTyped } from "../inspect/Outline";
import { OutlineRail } from "../inspect/OutlineRail";
import { familyOutline } from "../inspect/outlines";
import { FamilyViewBar, PictureViewBar, ViewBar, useTableViews } from "../inspect/ViewBar";
import { familyViews, heldBy, type FamilyView, type Surface } from "../inspect/views";
import { ImageOptions } from "../options/ImageOptions";
import { PdfOptions } from "../options/PdfOptions";
import { StripMetadataField } from "../options/StripMetadataField";
import { SplitField } from "../options/SplitField";
import { SvgSizeField } from "../options/SvgSizeField";
import { DataPreview, type TypesControl } from "../table/DataPreview";
import { NO_TYPES, READ_AS_TYPES, declaredFallbacks } from "../table/readAs";
import { columnTypeLabel } from "../table/types";
import { DocumentStage } from "./DocumentStage";
import { PagesOnPaper } from "./PagesOnPaper";
import { PicturePair, type PictureView } from "./PicturePair";
import { SplitPreview, splitBlocks } from "./SplitPreview";
import { StageHeader } from "./StageHeader";
import { StagePreview, hasStagePreview } from "./StagePreview";
import { VideoOptions } from "../options/VideoOptions";
import { VideoPlan } from "./VideoPlan";
import { DEFAULT_VIDEO_SELECTION, PLAN_ID, planMessages, type VideoSelection } from "../../video";
import { Facts, Notices } from "../bar/Notices";
import { TextOptions } from "../options/TextOptions";
import { RouteDefaultsContext, SettingRow } from "../options/SettingRow";
import { planName, planParts } from "../../plan";
import { DEFAULT_SAVING, place, type Saving } from "../../saving";
import { usePlannedOutput } from "../../hooks/usePlannedOutput";
import { SETTING_GROUPS, isDrawn, resetSettings, routeSettings, setByHand, type SettingValues, type ShownSetting } from "../../settingsRegistry";
import { proposable, targetTitle, type Routes } from "../../targets";

export function FilePanel(props: {
  conversionId?: string;
  phase: Extract<Phase, { name: "ready" | "converting" | "done" }>;
  target: string;
  setTarget: (t: string) => void;
  codec: string;
  setCodec: (c: string) => void;
  zstdLevel: string;
  setZstdLevel: (v: string) => void;
  rowGroupSize: string;
  setRowGroupSize: (v: string) => void;
  image: ImageOptionsValue;
  setImage: (next: ImageOptionsValue) => void;
  pdf: PdfOptionsValue;
  setPdf: (next: PdfOptionsValue) => void;
  audio?: AudioOptionsValue;
  setAudio?: (next: AudioOptionsValue) => void;
  textOptionsOpen: boolean | null;
  dialect: Dialect;
  applyDialect: (next: Dialect) => void;
  rereading?: boolean;
  columnTypesDefault?: ColumnTypesDefault;
  columnTypesTouched?: boolean;
  types?: Omit<TypesControl, "allText" | "detects">;
  onConvertAsText?: () => void;
  allSheets: boolean;
  setAllSheets: (v: boolean) => void;
  allFrames: boolean;
  setAllFrames: (v: boolean) => void;
  keepPartial?: boolean;
  setKeepPartial?: (v: boolean) => void;
  videoSelection?: VideoSelection;
  setVideoSelection?: (next: VideoSelection) => void;
  split?: Split | null;
  setSplit?: (next: Split | null) => void;
  splitPlan?: SplitPlanState | null;
  rowQuestion?: RowQuestion | null;
  rowAnswers?: RowAnswers;
  onSheetChange: (sheet: string | null) => void;
  onHtmlTables?: (tables: boolean) => void;
  onConvert: () => void;
  onAgain?: () => void;
  onCancel: () => void;
  onReset: () => void;
  error: AppError | null;
  onDismissError: () => void;
  onError: (e: unknown) => void;
  waitFor?: string;
  routes?: Routes;
  savePreset?: SavePreset;
  presetNotices?: readonly Message[];
  saving?: Saving;
  setSaving?: (next: Saving) => void;
}) {
  const t = useT();
  const { phase } = props;
  const scopeKey = `${props.conversionId ?? ""}\0${phase.path}`;
  const [videoPlans, setVideoPlans] = useState<Record<string, VideoPlanValue | null>>({});
  const planTarget = phase.name === "ready" ? props.target : phase.to;
  const videoPlanKey = `${scopeKey}\0${planTarget}`;
  const videoPlan = videoPlans[videoPlanKey] ?? null;
  const keepVideoPlan = useCallback((plan: VideoPlanValue | null) => setVideoPlans((kept) => ({ ...kept, [videoPlanKey]: plan })), [videoPlanKey]);
  const info = phase.info;
  const namesTables = holdsTables(info.format);
  const fits = useIconFits([phase.path]);
  const refusals = iconRefusals(targetsFor(info.format), [phase.path], fits);
  const targets = withoutRefusedIcons(targetsFor(info.format), refusals);
  const refusedTarget = refusals.some((refusal) => refusal.target === props.target);
  const { setTarget } = props;
  useEffect(() => {
    if (refusedTarget && targets.length > 0) setTarget(targets[0]);
  }, [refusedTarget, targets[0], setTarget]);
  const canConvert = targets.length > 0;
  const ready = phase.name === "ready";
  const done = phase.name === "done" ? phase : null;
  const beta = useContext(BetaNoticeContext);
  const inspect = useContext(InspectContext);
  const announce = useContext(AnnounceContext);
  const hand = props.types?.hand ?? NO_TYPES;
  const typed = ready && GUESSED_INPUTS.includes(info.format) ? props.types : undefined;
  const cutByLayout = props.dialect.fixedWidths.trim() !== "";
  const allText = cutByLayout || props.dialect.allStrings;
  const onAllTypes = (allText: boolean) => {
    typed?.onAll(allText);
    announce(t(allText ? "typesNowText" : "typesNowDetected"));
  };
  const allTypes = useRef(onAllTypes);
  allTypes.current = onAllTypes;
  const publishTypes = inspect?.types;
  const typesOffered = typed !== undefined && !cutByLayout;
  useEffect(() => {
    publishTypes?.(typesOffered ? (allText) => allTypes.current(allText) : null);
    return () => publishTypes?.(null);
  }, [publishTypes, typesOffered]);
  const showInspect = inspect?.show;
  const inputWanted = ready && (props.textOptionsOpen ?? info.looksNonTabular);
  useEffect(() => {
    if (inputWanted) showInspect?.({ group: "input", quiet: true });
  }, [inputWanted, phase.path, showInspect]);
  const betaRoutes = (ready && canConvert ? betaRoutesFor([info.format], props.target) : []).filter((route) => !beta.seen.includes(route));
  const planned = usePlannedOutput(
    props.saving && ready && targets.includes(props.target) && !props.allSheets && !props.allFrames ? phase.path : null,
    props.target,
    props.saving ?? DEFAULT_SAVING,
  );
  const splittable = ready && canSplit(info, props.target, props.allSheets);
  const split = splittable ? (props.split ?? null) : null;
  const splitBlocked = splitBlocks(split, props.splitPlan ?? null, t);
  const columnNames = info.columns.map((column) => column.name);
  const audio = props.audio ?? DEFAULT_AUDIO_OPTIONS;
  const videoSelection = props.videoSelection ?? DEFAULT_VIDEO_SELECTION;
  const video = ready && canConvert ? info.video : null;
  const filmTarget = familyOf(props.target) === "video";
  const soundTarget = isAudioTarget(props.target);
  const soundArgs = useMemo(
    () => (soundTarget ? audioArgs(audio, audioControlsFor(props.target)) : undefined),
    [soundTarget, audio, props.target],
  );
  const filmRoute = !!video && filmTarget;
  const videoRoute = filmRoute || (!!video && soundTarget);
  const planRefused = videoRoute && videoPlan?.outcome === "refuse";
  const sameFormat = ready && needsAudioChoice(phase.path, info.format, props.target, audio);
  const sameFormatNotice = {
    id: "audio-same-format",
    title: t("noticeAudioSameFormatTitle", { format: formatShortName(props.target, t) }),
    body: audioControlsFor(props.target).length > 0 ? t("noticeAudioSameFormatBody", { place: t("inspect") }) : t("noticeAudioSameFormatOther"),
  };
  const before = {
    info,
    target: done?.to ?? props.target,
    allFrames: props.allFrames,
    remembered: props.routes?.[info.format]?.to,
  };
  const readWith = (delimiter: string) => props.applyDialect({ ...props.dialect, delimiter });
  const readAs = (encoding: string) => props.applyDialect({ ...props.dialect, encoding });
  const extraNotices = ready ? (props.presetNotices ?? []) : [];
  const notices = !ready
    ? []
    : !canConvert
      ? lossesFirst([...extraNotices, ...dataMessages(info, t, readWith, readAs)])
      : beforeConvert(
        {
          ...before,
          blocking: [...(sameFormat ? [sameFormatNotice] : []), ...extraNotices],
          plan: videoRoute ? videoPlan : null,
          replaces: planned.output?.replaces ? baseName(planned.output.path) : null,
          mayReplace: (props.allSheets || props.allFrames) && props.saving?.ifExists === "replace",
          betaRoutes,
        },
        t,
        { readWith, readAs, gotIt: (route) => beta.markSeen([route]) },
      ).filter((message) => split === null || message.id !== "excel-rows");
  const changed = done ? whatChanged(before, done.outcome, t) : [];
  const underway =
    phase.name === "converting"
      ? beforeConvert({ ...before, plan: info.video && filmTarget ? videoPlan : null }, t).map(({ action, choices, ...message }) => message)
      : [];
  const noticesKey = `${scopeKey}>${props.target}`;
  const [noticesOpened, setNoticesOpened] = useState("");
  const onNoticesOpen = () => setNoticesOpened(noticesKey);
  const convert = () => {
    if (betaRoutes.length > 0 && (notices[0]?.once || noticesOpened === noticesKey)) beta.markSeen(betaRoutes);
    props.onConvert();
  };
  const details = done ? (done.outcome.noteDetails ?? []) : info.noteDetails;
  const facts = done ? [] : backgroundFacts(info.notes, info.noteDetails, t);
  const read = done?.readBack;
  const shown = read ?? info;
  const text = shown.document?.textPreview ?? shown.pdf?.textPreview ?? null;
  const titles = notices.map((message) => message.title).join(". ");
  useAnnounce(titles);
  const saidTitles = useRef({ scope: scopeKey, titles });
  const [asked, setAsked] = useState<{ scope: string; column: string; readAs: ReadAs }[]>([]);
  const currentAsked = useMemo(() => asked.filter((each) => each.scope === scopeKey), [asked, scopeKey]);
  useEffect(() => {
    const news = saidTitles.current.scope === scopeKey && titles !== saidTitles.current.titles;
    saidTitles.current = { scope: scopeKey, titles };
    if (props.rereading || currentAsked.length === 0) {
      if (asked.length > 0 && currentAsked.length === 0) setAsked([]);
      return;
    }
    setAsked([]);
    const kept = declaredFallbacks(info.noteDetails);
    const answers = currentAsked.flatMap(({ column, readAs }) => {
      const type = READ_AS_TYPES[readAs];
      const fallback = kept.find((each) => each.column === column);
      if (fallback) return news || fallback.readAs !== readAs ? [] : [t("noticeKeptAsTextTitle", { column })];
      return info.columns.some((read) => read.name === column && read.type === type) ? [t("typeNowIs", { column, type: columnTypeLabel(type, t) })] : [];
    });
    if (answers.length > 0) announce([...answers, ...(news && titles ? [titles] : [])].join(". "));
  }, [asked.length, currentAsked, props.rereading, scopeKey, titles]);
  const estimate = ready && targets.includes(props.target) && !sameFormat
    ? estimateSeconds(phase.path, info.format, props.target, info.fileBytes, info.audio?.durationSeconds ?? null)
    : null;
  const tablePdf = props.target === "pdf" && printsTable(info.format);
  const sheetsInPdf = tablePdf && props.allSheets;
  const pdfEstimate = usePdfPageEstimate(
    ready && tablePdf && info.fileBytes !== null && info.fileBytes <= PDF_ESTIMATE_MAX_BYTES && !(sheetsInPdf && props.pdf.sheets === "separate")
      ? { path: phase.path, sheet: props.allSheets ? null : (phase.sheet ?? null), allSheets: props.allSheets, pdf: props.pdf }
      : null,
  );

  const name = shownName(done ? done.outcome.outputPath : phase.path, t);
  const converting = phase.name === "converting" ? phase : null;
  const failure = ready && props.error && !isCancellation(props.error) ? props.error : null;
  const refusal = failure && excelRefusal(failure, t);
  const hasTextOptions =
    DIALECT_FORMATS.includes(info.format) || CAPTION_FORMATS.includes(info.format) || isFixedWidthFormat(info.format) || !!info.textReading;
  const framesOption = framesNeedOption(info, props.target);
  const partsOption = slidesNeedOption(info, props.target) || membersNeedOption(info, props.target);
  const wrote = !done
    ? null
    : done.outcome.document
      ? done.outcome.document.pages === null
        ? null
        : (["Pages", { count: done.outcome.document.pages }] as const)
      : familyOf(done.to) === "tabular"
        ? (["Rows", { count: done.outcome.rows }] as const)
        : read?.audio?.durationSeconds != null
          ? (["Duration", { duration: clockText(read.audio.durationSeconds) }] as const)
          : null;
  const leftOut = done?.outcome.document ? scansLeftOut(info, done.to) : 0;
  const written =
    wrote?.[0] === "Pages" && leftOut > 0
      ? t("pdfPagesWritten", { count: wrote[1].count, done: wrote[1].count - leftOut, total: wrote[1].count })
      : wrote && t(`proof${wrote[0]}`, wrote[1]);
  const checking = !!done && read === undefined;
  const staged = text === null && !shown.image && hasStagePreview(shown);
  const readCaption =
    !done || read === undefined
      ? null
      : read === null
        ? [t("captionSourceView")]
        : text !== null
          ? [t("readBackDocument"), ...(read.document && read.document.images > 0 ? [t("readBackPictures")] : [])]
          : read.image
            ? info.image
              ? null
              : [t("readBackImage")]
            : staged || read.sample.length === 0
              ? null
              : [t("readBackRows", { count: read.sample.length })];
  const doneFacts = !done
    ? null
    : read
      ? [
          ...metaItems(read, t, false),
          t("resultFrom", { name: shownName(phase.path, t), size: formatBytes(done.outcome.inputBytes, t.lang) }),
        ]
      : [
        formatShortName(done.to, t),
        done.outcome.document
          ? done.outcome.document.pages === null
            ? null
            : t("pageCount", { count: done.outcome.document.pages })
          : familyOf(done.to) === "tabular"
            ? t("rowCount", { count: done.outcome.rows })
            : null,
        t("sizeTransition", {
          from: formatBytes(done.outcome.inputBytes, t.lang),
          to: formatBytes(done.outcome.outputBytes, t.lang),
        }),
        sizeChange(done.outcome.inputBytes, done.outcome.outputBytes, t),
      ].filter((fact) => fact !== null);
  const convertLabel =
    props.allSheets && !(sheetsInPdf && props.pdf.sheets === "combined")
      ? t(namesTables ? "convertTables" : "convertSheets", { count: info.sheetNames.length })
      : props.allFrames && info.image && props.target !== "pdf"
        ? t("convertFrames", { count: info.image.frames })
        : props.allFrames && membersNeedOption(info, props.target)
          ? t("convertMembers", { count: info.font?.members ?? 0 })
          : props.allFrames && slidesNeedOption(info, props.target)
            ? t("convertSlides", { count: info.presentation?.slides ?? 0 })
            : t("convert");
  const readingBack = converting?.stage === "checking";
  const progressDetail = !converting || readingBack
    ? null
    : info.format === "markdown"
      ? t("markdownProgress")
      : info.pdf
        ? converting.stage === "reflowing" && converting.totalPages !== null
          ? t("pdfProgressReflowing", {
              count: converting.totalPages,
              done: converting.completedPages ?? 0,
              total: converting.totalPages,
            })
          : converting.stage === "writing"
            ? t("pdfProgressWriting")
            : t("pdfProgressReading")
        : tablePdf && converting.totalPages !== null
          ? t("pdfPagesWritten", {
              count: converting.totalPages,
              done: converting.completedPages ?? 0,
              total: converting.totalPages,
            })
          : converting.rows > 0
            ? t("readingRow", { row: converting.rows })
            : null;

  const sheetField = info.sheetNames.length > 1 && phase.name === "ready" && (
    <SettingRow setting="sheet">
      <label className="field">
        <span>{t(namesTables ? "table" : "sheet")}</span>
        <select
          value={props.allSheets ? ALL_SHEETS : (phase.sheet ?? info.inspectedSheet ?? info.sheetNames[0])}
          onChange={(e) => {
            if (e.target.value === ALL_SHEETS) {
              props.setAllSheets(true);
            } else {
              props.setAllSheets(false);
              props.onSheetChange(e.target.value);
            }
          }}
        >
          {info.sheetNames.map((sheet) => (
            <option key={sheet} value={sheet}>
              {displayName(sheet)}
            </option>
          ))}
          <option value={ALL_SHEETS}>{t(namesTables ? "allTables" : "allSheets")}</option>
        </select>
      </label>
    </SettingRow>
  );
  const textByDefault = GUESSED_INPUTS.includes(info.format) && allTextFor(props.columnTypesDefault ?? "guessed", props.target);
  const everySheet = info.format === "mbox" || (info.format === "pdf" && (props.target === "xlsx" || props.target === "ods"));
  const routeDefaults = {
    columnTypes: cutByLayout || textByDefault ? "typesEveryText" : "typesDetected",
    pageSize: printsTable(info.format) ? "pdfPageSizeA4" : "pdfPageSizeOriginal",
    sheet: everySheet ? "defaultEvery" : "defaultFirst",
  } as const;
  const options = (
    <RouteDefaultsContext.Provider value={routeDefaults}>
      {(info.format === "html" || info.format === HTML_TABLES) && props.onHtmlTables && (
        <SettingRow setting="htmlTables">
          <label className="check">
            <input type="checkbox" checked={info.format === HTML_TABLES} onChange={(e) => props.onHtmlTables?.(e.target.checked)} />
            <span>{t("readHtmlTables")}</span>
          </label>
        </SettingRow>
      )}
      {sheetField}
      {framesOption && (
        <SettingRow setting="parts">
          <label className="check">
            <input type="checkbox" checked={props.allFrames} onChange={(e) => props.setAllFrames(e.target.checked)} />
            <span>{t(framesOptionKey(props.target))}</span>
          </label>
        </SettingRow>
      )}
      {partsOption && (
        <>
          <SettingRow setting="parts">
            <label className="check">
              <input type="checkbox" checked={props.allFrames} onChange={(e) => props.setAllFrames(e.target.checked)} />
              <span>{t(membersNeedOption(info, props.target) ? "allMembers" : "allSlides")}</span>
            </label>
          </SettingRow>
          {props.allFrames && props.setKeepPartial && (
            <SettingRow setting="keepPartial">
              <label className="check">
                <input
                  type="checkbox"
                  checked={props.keepPartial ?? false}
                  onChange={(e) => props.setKeepPartial?.(e.target.checked)}
                />
                <span>{t(membersNeedOption(info, props.target) ? "keepPartialMembers" : "keepPartialSlides")}</span>
              </label>
            </SettingRow>
          )}
        </>
      )}
      {hasTextOptions && (
        <TextOptions
          encodingOnly={!DIALECT_FORMATS.includes(info.format) && !isFixedWidthFormat(info.format)}
          fixedWidths={info.format === "fwf" ? "only" : isFixedWidthFormat(info.format) ? "optional" : undefined}
          dialect={props.dialect}
          apply={props.applyDialect}
          reading={info.textReading}
          perColumn={hand.length > 0}
          onAllTypes={typed && onAllTypes}
        />
      )}
      {canConvert && (
        <>
          {video && props.setVideoSelection && (
            <VideoOptions video={video} planned={filmRoute} selection={videoSelection} setSelection={props.setVideoSelection} />
          )}
          <StripMetadataField options={props.image} setOptions={props.setImage} />
          {props.target === "parquet" && (
            <AdvancedOptions
              codec={props.codec}
              setCodec={props.setCodec}
              zstdLevel={props.zstdLevel}
              setZstdLevel={props.setZstdLevel}
              rowGroupSize={props.rowGroupSize}
              setRowGroupSize={props.setRowGroupSize}
            />
          )}
          {splittable && props.setSplit && <SplitField split={split} setSplit={props.setSplit} columns={columnNames} />}
          {isImageTarget(props.target) && (
            <ImageOptions
              target={props.target}
              options={props.image}
              setOptions={props.setImage}
            />
          )}
          {info.format === "svg" && (props.target === "png" || props.target === "pdf") && (
            <SvgSizeField options={props.image} setOptions={props.setImage} />
          )}
          {props.target === "pdf" && (info.image || tablePdf) && (
            <PdfOptions
              options={props.pdf}
              setOptions={props.setPdf}
              tables={tablePdf}
              sheets={sheetsInPdf}
              estimate={pdfEstimate}
            />
          )}
          {props.setAudio && isAudioTarget(props.target) && (
            <AudioOptions
              controls={audioControlsFor(props.target)}
              options={audio}
              setOptions={props.setAudio}
            />
          )}
        </>
      )}
    </RouteDefaultsContext.Provider>
  );
  const unset = ready && canConvert && !targets.includes(props.target);
  const sheetChosen = phase.name === "ready" ? phase.sheet : null;
  const sheetByDefault = info.skippedEmptySheet ? info.inspectedSheet : info.sheetNames[0];
  const values: SettingValues = {
    codec: props.codec,
    image: props.image,
    pdf: props.pdf,
    audio,
    dialect: props.dialect,
    video: videoSelection,
    zstdLevel: props.zstdLevel,
    rowGroupSize: props.rowGroupSize,
    textByDefault,
    columnTypes: hand,
    htmlTables: info.format === HTML_TABLES,
    sheet: props.allSheets ? ALL_SHEETS : sheetChosen === null || sheetChosen === sheetByDefault ? "" : sheetChosen,
    parts: props.allFrames,
    keepPartial: props.keepPartial ?? false,
    split: props.split ?? null,
  };
  const drawn: ShownSetting[] = routeSettings(info, canConvert ? props.target : "", props)
    .filter(isDrawn)
    .map((setting) => (cutByLayout && setting.id === "columnTypes" ? { ...setting, why: "outlineChangeTypes" } : setting));
  const byHand = setByHand(
    drawn.map((setting) => setting.id),
    values,
  );
  const everyday = drawn
    .filter((setting) => setting.level === "everyday" || byHand.includes(setting.id))
    .map((setting) => setting.id);
  const publish = inspect?.publish;
  const routeRows = ready
    ? drawn.map((setting) => ({
        id: setting.id,
        label: t(setting.label),
        group: t(SETTING_GROUPS.find(([group]) => group === setting.group)![1]),
        inAdjust: everyday.includes(setting.id),
      }))
    : [];
  const routeKey = JSON.stringify(routeRows);
  useEffect(() => {
    publish?.(routeRows);
    return () => publish?.([]);
  }, [publish, routeKey]);
  const parts = planParts({ ...values, sheet: props.allSheets ? ALL_SHEETS : (sheetChosen ?? ""), info, target: props.target, allFrames: props.allFrames }, t);
  const where =
    props.saving &&
    place(props.saving, planned.output, t, planned.refused === null ? undefined : errorTitle(t, planned.refused));
  const resetByHand = () => {
    const next = resetSettings(byHand, values);
    if (next.codec !== values.codec) props.setCodec(next.codec);
    if (next.image !== values.image) props.setImage(next.image);
    if (next.pdf !== values.pdf) props.setPdf(next.pdf);
    if (next.audio !== values.audio) props.setAudio?.(next.audio);
    if (next.video !== values.video) props.setVideoSelection?.(next.video);
    if (next.columnTypes !== values.columnTypes) typed?.onAll(next.dialect.allStrings);
    if (next.dialect !== values.dialect) props.applyDialect(next.dialect);
    if (next.zstdLevel !== values.zstdLevel) props.setZstdLevel(next.zstdLevel);
    if (next.rowGroupSize !== values.rowGroupSize) props.setRowGroupSize(next.rowGroupSize);
    if (next.parts !== values.parts) props.setAllFrames(next.parts);
    if (next.keepPartial !== values.keepPartial) props.setKeepPartial?.(next.keepPartial);
    if (next.split !== values.split) props.setSplit?.(next.split);
    if (next.htmlTables !== values.htmlTables) {
      props.onHtmlTables?.(false);
    } else if (next.sheet !== values.sheet) {
      props.setAllSheets(false);
      if (sheetChosen !== null) props.onSheetChange(null);
    }
  };
  const savingControl = props.saving &&
    props.setSaving && {
      saving: props.saving,
      planned: planned.output,
      refused: planned.refused,
      onChange: props.setSaving,
    };
  const otherTargets = targets
    .filter((fmt) => fmt !== props.target)
    .map((fmt) => ({ value: fmt, label: formatShortName(fmt, t), beta: isBetaRoute(info.format, fmt) }));
  const from = formatShortName(info.format, t);
  const to = formatShortName(props.target, t);
  const inspecting = !!inspect?.open;
  const tableShown =
    !checking && text === null && !shown.image && !staged && shown.family === "tabular" && shown.columns.length > 0;
  const pictureShown = !checking && text === null && !!shown.image;
  const reading = !isTyped(info.columns) ? "allText" : GUESSED_INPUTS.includes(info.format) ? "choice" : "fileTypes";
  const views = useTableViews(
    inspecting && tableShown && !done && reading === "choice"
      ? {
          path: phase.path,
          sheet: info.inspectedSheet ?? null,
          dialect: props.dialect,
          target: props.target,
          columns: info.columns.map((column) => column.name),
          stored: info.sample,
        }
      : null,
  );
  const [pictureViewState, setPictureViewState] = useState<{ scope: string; view: PictureView }>({ scope: scopeKey, view: "both" });
  const pictureView = pictureViewState.scope === scopeKey ? pictureViewState.view : "both";
  const setPictureView = useCallback((view: PictureView) => setPictureViewState({ scope: scopeKey, view }), [scopeKey]);
  const [adjustingScope, setAdjustingScope] = useState<string | null>(null);
  const adjusting = adjustingScope === scopeKey;
  const setAdjusting = useCallback((open: boolean) => setAdjustingScope(open ? scopeKey : null), [scopeKey]);
  const paged = !done && canConvert && !!info.image && props.target === "pdf";
  const pagePlan = usePdfPagePlan(paged ? { path: phase.path, pdf: props.pdf, allFrames: props.allFrames } : null);
  const pictureChoice = inspecting && !!done && !!read?.image && !!info.image;
  const [column, setColumn] = useState<{ scope: string; at: number } | null>(null);
  const chosen = inspecting && column?.scope === scopeKey && column.at < shown.columns.length ? column : null;
  const current = chosen?.at ?? null;
  const stageTarget = done?.to ?? props.target;
  const paper = paged && pagePlan?.status === "ready" ? pagePlan : null;
  const surface: Surface | null = checking ? null : text !== null ? "document" : paged ? (paper ? "paper" : null) : shown.image ? null : staged ? "preview" : null;
  const viewChoices = inspecting ? familyViews(surface, shown, paper?.plan ?? null, t) : [];
  const [viewChoice, setViewChoice] = useState<{ scope: string; view: FamilyView } | null>(null);
  const familyView = viewChoices.length < 2 ? null : viewChoice?.scope === scopeKey && viewChoices.includes(viewChoice.view) ? viewChoice.view : viewChoices[0];
  const rail = familyOutline(
    surface,
    shown,
    {
      held: heldBy(surface, familyView, shown, stageTarget, !done),
      target: stageTarget,
      pictureLeftOut: !done && stageMarks(shown, stageTarget, ready ? notices : underway).picture !== null,
      plan: paper?.plan,
      original: paper?.original,
    },
    t,
  );
  const [railChoice, setRailChoice] = useState<{ scope: string; kind: string; row: number } | null>(null);
  const railRow =
    inspecting && rail && railChoice?.scope === scopeKey && railChoice.kind === rail.kind && rail.rows[railChoice.row]?.target !== undefined
      ? railChoice.row
      : null;

  return (
    <section
      className="panel filestage"
      data-family={info.family}
      aria-label={t(failure ? "stageFailedLabel" : "stageLabel", { name })}
      aria-busy={converting ? true : undefined}
      data-sentence={[...parts, ...(where?.parts ?? [])].map((part) => part.text).join(" · ")}
      data-readback={!done || read === undefined ? undefined : read ? "file" : "original"}
    >
      <StageHeader
        name={name}
        family={info.family}
        facts={doneFacts ?? metaItems(info, t)}
        tools={{
          copyName: baseName(done ? done.outcome.outputPath : phase.path),
          removable: !converting,
          open: converting ? null : done ? { path: done.outcome.outputPath, role: "result" } : { path: phase.path, role: "source" },
          inspect: inspect && { open: inspect.open, toggle: inspect.toggle },
          onError: props.onError,
        }}
      >
        {ready && (
          <button className="ghost" onClick={props.onReset} type="button">
            {t("chooseAnother")}
          </button>
        )}
      </StageHeader>

      {sheetField}

      {split && props.setSplit && <SplitPreview split={split} setSplit={props.setSplit} columns={columnNames} plan={props.splitPlan ?? null} />}

      {inspecting && tableShown && !done && <ViewBar reading={reading} views={views} />}

      {pictureChoice && !checking && <PictureViewBar view={pictureView} setView={setPictureView} />}

      <FamilyViewBar views={viewChoices} view={familyView} setView={(view) => setViewChoice({ scope: scopeKey, view })} />

      <OutlineMarkContext.Provider value={railRow === null ? null : (rail?.rows[railRow].target ?? null)}>
      {checking ? (
        <p className="data__caption" data-checking="">
          {t("checkingFile")}
        </p>
      ) : text !== null ? (
        <DocumentStage
          info={shown}
          name={name}
          text={text}
          target={stageTarget}
          notices={ready ? notices : underway}
          before={!done}
          structure={familyView === "structure"}
        />
      ) : paged ? (
        pagePlan === null ? (
          <p className="data__caption" role="status" data-planning="">
            {t("pagesPlanning")}
          </p>
        ) : pagePlan.status === "ready" ? (
          <PagesOnPaper
            path={phase.path}
            name={name}
            plan={pagePlan.plan}
            original={pagePlan.original}
            marginMm={pagePlan.marginMm}
            marginShown={adjusting || inspecting}
            only={familyView === "onePage" ? (railRow ?? 0) + 1 : undefined}
          />
        ) : null
      ) : shown.image ? (
        <PicturePair
          info={info}
          path={phase.path}
          result={
            done
              ? {
                  path: done.outcome.outputPath,
                  format: done.to,
                  bytes: done.outcome.outputBytes,
                  sourceBytes: done.outcome.inputBytes,
                  read: read ?? null,
                }
              : null
          }
          view={pictureChoice ? pictureView : "both"}
        />
      ) : staged ? (
        <StagePreview
          info={shown}
          name={name}
          target={stageTarget}
          audio={audio}
          readBack={!done ? undefined : read ? "file" : "original"}
          view={familyView === "streams" || familyView === "tags" ? familyView : undefined}
        />
      ) : shown.family !== "tabular" && shown.columns.length === 0 ? null : (
        <DataPreview
          key={props.conversionId ?? ""}
          info={shown}
          facts={facts}
          flags={columnFlags(details, t)}
          target={stageTarget}
          caption={readCaption?.[0]}
          label={read ? t("readBackLabel", { name }) : undefined}
          path={phase.path}
          columnTypes={
            done
              ? undefined
              : {
                  allText: allText && hand.length === 0,
                  mixed: hand.length > 0,
                  perColumn: allText && hand.length > 0 ? { changeable: ready } : undefined,
                  touched: props.columnTypesTouched ?? false,
                  setting: cutByLayout ? undefined : props.columnTypesDefault ?? "guessed",
                  onChange: !ready || cutByLayout
                    ? undefined
                    : typed
                      ? onAllTypes
                      : (allStrings) => props.applyDialect({ ...props.dialect, allStrings }),
                }
          }
          types={
            typed && !read
              ? {
                  ...typed,
                  allText,
                  detects: !cutByLayout,
                  onAll: onAllTypes,
                  onColumn: (column, readAs) => {
                    typed.onColumn(column, readAs);
                    setAsked((all) => [...all.filter((each) => each.column !== column || each.scope !== scopeKey), { scope: scopeKey, column, readAs }]);
                  },
                }
              : undefined
          }
          reading={read ? undefined : { allText, hand }}
          fallbacks={declaredFallbacks(details)}
          refused={refusal?.mark}
          views={inspecting && tableShown && !done ? views : undefined}
          chosen={chosen}
        />
      )}
      </OutlineMarkContext.Provider>

      {readCaption !== null && (text !== null || shown.image) && (
        <p className="data__caption">
          {readCaption.map((part) => (
            <span key={part}>{part}</span>
          ))}
        </p>
      )}

      {(text !== null || shown.image || staged) && <Facts facts={facts} />}

      {done && <Facts facts={unexplainedNotes(done.outcome.notes, done.outcome.noteDetails)} />}

      {ready && !canConvert && <Notices messages={notices} />}

      {ready && canConvert && (
        <>
          {videoRoute && (
            <VideoPlan path={phase.path} target={props.target} selection={videoSelection} audio={soundArgs} stripMetadata={props.image.stripMetadata} onPlan={keepVideoPlan} />
          )}
          <IconRefusals refusals={refusals} />
        </>
      )}

      {ready && props.rowQuestion && props.rowAnswers ? (
        <RowQuestionFace
          question={props.rowQuestion}
          answers={props.rowAnswers}
          targets={otherTargets}
          onChoose={props.setTarget}
        />
      ) : failure && refusal ? (
        <ExcelRefusalFace
          refusal={refusal}
          name={shownName(phase.path, t)}
          target={props.target}
          targets={otherTargets}
          onChoose={(next) => {
            props.setTarget(next);
            props.onDismissError();
          }}
          waitFor={props.waitFor}
          onReadAsText={
            refusal.fixedByText && GUESSED_INPUTS.includes(info.format) && !props.dialect.allStrings
              ? props.onConvertAsText
              : undefined
          }
        />
      ) : failure ? (
        <FailedFace
          key={scopeKey}
          error={failure}
          tried={phase.name === "ready" && phase.lastOutcome === "failed"}
          waitFor={props.waitFor}
          onRetry={convert}
          onDismiss={props.onDismissError}
          notices={notices}
          onNoticesOpen={onNoticesOpen}
        />
      ) : (
        ready &&
        canConvert && (
          <ReadyFace
            key={scopeKey}
            targets={targets.map((fmt) => ({
              value: fmt,
              label: formatShortName(fmt, t),
              beta: isBetaRoute(info.format, fmt),
            }))}
            target={props.target}
            setTarget={props.setTarget}
            targetTitle={targetTitle(info.format, unset ? "" : props.target, proposable(info, targets), props.routes ?? {}, t, info.rowCount)}
            plan={
              unset || inspect?.open
                ? undefined
                : {
                    parts,
                    place: where?.parts,
                    title: where?.title,
                    saving: savingControl || undefined,
                    name: planName(parts, everyday.length > 0, t, where),
                    from,
                    to,
                    rows: everyday,
                    set: byHand,
                    more: drawn.length > everyday.length,
                    onReset: resetByHand,
                    onSavePreset: props.savePreset,
                    onAllSettings: showInspect && (() => showInspect({})),
                    onOpenChange: setAdjusting,
                    settings: options,
                  }
            }
            estimate={estimate === null ? null : estimateText(estimate, t)}
            notices={notices}
            onNoticesOpen={onNoticesOpen}
            convertLabel={convertLabel}
            onConvert={convert}
            blocked={!!props.rereading || unset || sameFormat || planRefused || splitBlocked !== null || props.waitFor !== undefined}
            blockedTitle={
              props.rereading
                ? t("convertWaitRows")
                : unset
                  ? t("convertNeedsFormat")
                  : sameFormat
                    ? t("convertChooseFormat")
                    : planRefused && videoPlan
                      ? planMessages(videoPlan, t)[0].title
                      : (splitBlocked ?? props.waitFor)
            }
            busy={props.rereading}
            describedBy={notices.length > 0 ? NOTICE_TOKEN_ID : filmRoute ? PLAN_ID : undefined}
            note={props.rereading ? t("reading", { name: shownName(phase.path, t) }) : undefined}
            stopped={!!props.error || (phase.name === "ready" && phase.lastOutcome === "stopped")}
            refusal={pagePlan?.status === "refused" ? pagePlan.error : null}
          />
        )
      )}

      {converting && (
        <ConvertingFace
          operationId={converting.operationId}
          percent={converting.percent}
          stageKey={converting.stage ?? "rows"}
          title={readingBack ? t("checkingFile") : t("convertingTo", { format: formatShortName(props.target, t) })}
          progressName={t("progressAria", { name })}
          detail={progressDetail}
          note={readingBack ? t("checkingFileNote") : t("appearsWhenComplete", { format: formatShortName(props.target, t) })}
          saved={readingBack}
          cancelRequested={converting.cancelRequested}
          onCancel={props.onCancel}
        >
          {props.error && <BarError error={props.error} onDismiss={props.onDismissError} />}
        </ConvertingFace>
      )}

      {done && (
        <DoneFace
          title={t("convertedTo", { format: formatShortName(done.to, t) })}
          beta={isBetaRoute(info.format, done.to)}
          outputPath={done.outcome.outputPath}
          elapsedMs={done.elapsedMs}
          onReset={props.onReset}
          onError={props.onError}
          proof={{
            written,
            problems: changed.length,
            level: done.outcome.verification,
            replaced: done.outcome.replaced,
            to: done.to,
          }}
          summary={(version) =>
            copySummary(
              {
                output: done.outcome.outputPath,
                source: phase.path,
                to: done.to,
                written,
                inputBytes: done.outcome.inputBytes,
                outputBytes: done.outcome.outputBytes,
                durationMs: done.elapsedMs,
                verification: done.outcome.verification,
                replaced: done.outcome.replaced,
                options: done.options,
                version,
              },
              t,
            )
          }
          summaryTitle={t(wrote ? "copySummaryTitle" : "copySummaryTitlePlain", {
            noun: wrote ? t(`summaryWord${wrote[0]}`) : "",
            detail: t(done.outcome.document && done.outcome.verification ? "summaryWordChecks" : "summaryWordOptions"),
          })}
          onAgain={props.onAgain}
          waitFor={props.waitFor}
          changed={changed}
        >
          {props.error && <BarError error={props.error} onDismiss={props.onDismissError} />}
        </DoneFace>
      )}

      <Outline kind={tableShown ? "columns" : rail ? rail.kind : pictureShown ? "picture" : null}>
        {rail && !tableShown ? (
          <OutlineRail outline={rail} current={railRow} onChoose={(row) => setRailChoice({ scope: scopeKey, kind: rail.kind, row })} />
        ) : tableShown ? (
          <ColumnsOutline
            format={shown.format}
            columns={shown.columns}
            differ={done ? null : (views.diff?.columns ?? null)}
            current={current}
            onChoose={(at) => setColumn({ scope: scopeKey, at })}
            perColumn={!done && hand.length > 0}
            changeable={typed !== undefined}
          />
        ) : (
          <PictureOutline info={shown} />
        )}
      </Outline>

      <InspectPanel
        path={phase.path}
        info={info}
        messages={done ? changed : ready ? notices : underway}
        done={!!done}
        settings={ready ? { from, to, rows: drawn, set: byHand, options, onReset: resetByHand, saving: savingControl } : null}
      />
    </section>
  );
}
