import { useContext, useEffect, useRef, useState } from "react";
import { allTextForPath, type ColumnTypesDefault } from "../../columnTypes";
import {
  IMAGE_QUALITY_DEFAULT,
  ROW_GROUP_SIZE_DEFAULT,
  ZSTD_DEFAULT_LEVEL,
  familyOf,
  formatShortName,
  isCaptionFormat,
  isFixedWidthFormat,
  pathFormat,
} from "../../formats";
import { useT } from "../../hooks/useI18n";
import { InspectContext } from "../../hooks/useInspect";
import { useNarrow } from "../../hooks/useNarrow";
import { toAppError } from "../../i18n";
import type { AppError, Family } from "../../ipc.generated";
import { resetSettings, setByHand, unreadSettings, type SettingValues } from "../../settingsRegistry";
import { shownName } from "../../shownName";
import { DEFAULT_AUDIO_OPTIONS, DEFAULT_PDF_OPTIONS, baseName, type Dialect, type Phase } from "../../state";
import { DEFAULT_VIDEO_SELECTION } from "../../video";
import { Bar, FailedFace } from "../bar/ActionBar";
import { ERROR_TEXT_ID } from "../bar/ErrorNotice";
import { InspectPanel } from "../inspect/InspectPanel";
import { TextOptions, type DialectField } from "../options/TextOptions";
import { NO_TYPES } from "../table/readAs";
import { StageHeader } from "./StageHeader";

const DEFAULT_VALUES: Omit<SettingValues, "dialect" | "textByDefault"> = {
  codec: "snappy",
  image: { quality: IMAGE_QUALITY_DEFAULT, lossless: false, stripMetadata: true },
  pdf: DEFAULT_PDF_OPTIONS,
  audio: DEFAULT_AUDIO_OPTIONS,
  video: DEFAULT_VIDEO_SELECTION,
  zstdLevel: String(ZSTD_DEFAULT_LEVEL),
  rowGroupSize: String(ROW_GROUP_SIZE_DEFAULT),
  columnTypes: NO_TYPES,
  htmlTables: false,
  sheet: "",
  parts: false,
  keepPartial: false,
  split: null,
};

function rejectedOption(error: AppError | null): DialectField | undefined {
  if (error?.kind === "invalid-delimiter") return "delimiter";
  if (error?.kind === "invalid-fixed-widths") return "fixedWidths";
  if (error?.kind !== "invalid-dialect-marker") return undefined;
  return error.fields.option as DialectField;
}

export function UnreadStage(props: {
  phase: Extract<Phase, { name: "unread" }>;
  rereading: boolean;
  target: string;
  dialect: Dialect;
  applyDialect: (next: Dialect) => void;
  columnTypesDefault: ColumnTypesDefault;
  onReset: () => void;
  error: AppError | null;
}) {
  const t = useT();
  const inspect = useContext(InspectContext);
  const { phase, dialect, applyDialect, error } = props;
  const [refused, setRefused] = useState<{ over: AppError | null; error: AppError } | null>(null);
  const toolError = refused?.over === error ? refused.error : null;
  const shownError = toolError ?? error;
  const { path } = phase;
  const showInspect = inspect?.show;
  const covers = useRef(false);
  covers.current = useNarrow() && error !== null;
  useEffect(() => {
    setRefused(null);
    if (!covers.current) showInspect?.({ group: "input", quiet: true });
  }, [path, showInspect]);
  const name = shownName(path, t);
  const format = pathFormat(path) ?? "";
  const rows = unreadSettings(format);
  const values: SettingValues = {
    ...DEFAULT_VALUES,
    dialect,
    textByDefault: allTextForPath(props.columnTypesDefault, props.target, path),
  };
  const set = setByHand(
    rows.map((row) => row.id),
    values,
  );
  const wantsLayout = !shownError && format === "fwf";

  return (
    <section
      className="panel filestage"
      data-unread=""
      aria-label={t(shownError ? "stageFailedLabel" : "stageLabel", { name })}
      aria-busy={props.rereading || undefined}
    >
      <StageHeader
        name={name}
        family={familyOf(format) as Family}
        facts={[formatShortName(format, t)]}
        tools={{
          copyName: baseName(path),
          removable: true,
          open: format === "fwf" ? null : { path, role: "source" },
          inspect: inspect && { open: inspect.open, toggle: inspect.toggle },
          onError: (e) => setRefused({ over: error, error: toAppError(e) }),
        }}
      >
        <button className="ghost" onClick={props.onReset} type="button">
          {t("chooseAnother")}
        </button>
      </StageHeader>

      {(props.rereading || wantsLayout) && (
        <Bar face="ready">
          <div className="bar__row">
            <p className="bar__note" role="status" data-focus={props.rereading ? "reading" : undefined}>
              {props.rereading ? t("reading", { name }) : t("unreadLayout", { field: t("fixedWidths"), place: t("inspect") })}
            </p>
          </div>
        </Bar>
      )}
      {!props.rereading && shownError && (
        <FailedFace
          error={shownError}
          tried={false}
          onRetry={() => applyDialect(dialect)}
          onDismiss={toolError ? () => setRefused(null) : undefined}
        />
      )}

      <InspectPanel
        path={path}
        info={null}
        messages={[]}
        done={false}
        settings={{
          from: formatShortName(format, t),
          rows,
          set,
          onReset: () => applyDialect(resetSettings(set, values).dialect),
          options: (
            <TextOptions
              encodingOnly={isCaptionFormat(format)}
              fixedWidths={format === "fwf" ? "only" : isFixedWidthFormat(format) ? "optional" : undefined}
              dialect={dialect}
              apply={applyDialect}
              invalidField={rejectedOption(error)}
              errorId={toolError ? undefined : ERROR_TEXT_ID}
            />
          ),
        }}
      />
    </section>
  );
}
