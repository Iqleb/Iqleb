import { useEffect, useId, useState } from "react";
import { useT } from "../../hooks/useI18n";
import { READING_SOURCE_KEYS } from "../../fileFacts";
import type { Translator } from "../../i18n";
import type { ReadingSource, TextReading } from "../../ipc.generated";
import { separatorName } from "../../messages";
import { INPUT_ENCODINGS, type Dialect } from "../../state";
import type { SettingId } from "../../settingsRegistry";
import { SettingRow } from "./SettingRow";

export type DialectField = "delimiter" | "quote" | "escape" | "comment" | "fixedWidths";

function inUse(name: string, source: ReadingSource, t: Translator): string {
  return t("textInUse", { name, source: t(READING_SOURCE_KEYS[source]) });
}

function DialectField(props: {
  setting: SettingId;
  label: string;
  hint: string;
  disabled?: boolean;
  invalid: boolean;
  errorId?: string;
  status?: string;
  value: string;
  onCommit: (next: string) => void;
}) {
  const nameId = useId();
  const hintId = useId();
  const statusId = useId();
  const [draft, setDraft] = useState(props.value);
  useEffect(() => setDraft(props.value), [props.value]);
  const commit = () => {
    if (draft !== props.value) props.onCommit(draft);
  };
  const described = [hintId, props.status && statusId, props.invalid && props.errorId].filter(Boolean).join(" ");
  return (
    <SettingRow setting={props.setting}>
      <label className="field">
        <span id={nameId}>{props.label}</span>
        <input
          type="text"
          aria-labelledby={nameId}
          value={draft}
          disabled={props.disabled}
          aria-invalid={props.invalid || undefined}
          aria-describedby={described}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === "Enter") commit();
          }}
        />
        <small id={hintId} className="muted">{props.hint}</small>
        {props.status && <small id={statusId} className="muted">{props.status}</small>}
      </label>
    </SettingRow>
  );
}

export function TextOptions(props: {
  dialect: Dialect;
  apply: (next: Dialect) => void;
  perColumn?: boolean;
  onAllTypes?: (allText: boolean) => void;
  invalidField?: DialectField;
  fixedWidths?: "optional" | "only";
  encodingOnly?: boolean;
  errorId?: string;
  reading?: TextReading | null;
}) {
  const t = useT();
  const encodingId = useId();
  const encodingStatusId = useId();
  const { dialect, apply, reading } = props;
  const delimiterShown = reading?.delimiter ? separatorName(reading.delimiter, t) : null;
  const layoutGiven = dialect.fixedWidths.trim() !== "";

  return (
    <>
      <SettingRow setting="encoding">
      <label className="field">
        <span id={encodingId}>{t("inputEncoding")}</span>
        <select
          aria-labelledby={encodingId}
          aria-describedby={reading ? encodingStatusId : undefined}
          value={dialect.encoding}
          onChange={(e) => apply({ ...dialect, encoding: e.target.value })}
        >
          <option value="">{t("inputEncodingAuto")}</option>
          {INPUT_ENCODINGS.map(({ value, label }) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
        {reading && <small id={encodingStatusId} className="muted">{inUse(reading.encoding, reading.encodingSource, t)}</small>}
      </label>
      </SettingRow>
      {!props.encodingOnly && props.fixedWidths && (
        <DialectField
          setting="fixedWidths"
          label={t("fixedWidths")}
          hint={t(props.fixedWidths === "only" ? "fixedWidthsHintOnly" : "fixedWidthsHint")}
          invalid={props.invalidField === "fixedWidths"}
          errorId={props.errorId}
          value={dialect.fixedWidths}
          onCommit={(draft) => {
            const fixedWidths = draft.trim();
            if (fixedWidths !== dialect.fixedWidths) apply({ ...dialect, fixedWidths });
          }}
        />
      )}
      {!props.encodingOnly && props.fixedWidths !== "only" && (
        <>
          <DialectField
            setting="separator"
            label={t("delimiter")}
            hint={t("delimiterHint")}
            status={reading && delimiterShown ? inUse(delimiterShown, reading.delimiterSource, t) : undefined}
            disabled={layoutGiven}
            invalid={props.invalidField === "delimiter"}
            errorId={props.errorId}
            value={dialect.delimiter}
            onCommit={(delimiter) => apply({ ...dialect, delimiter })}
          />
          <DialectField
            setting="quote"
            label={t("quote")}
            hint={t("quoteHint")}
            disabled={layoutGiven}
            invalid={props.invalidField === "quote"}
            errorId={props.errorId}
            value={dialect.quote}
            onCommit={(quote) => apply({ ...dialect, quote })}
          />
          <DialectField
            setting="escape"
            label={t("escape")}
            hint={t("escapeHint")}
            disabled={layoutGiven}
            invalid={props.invalidField === "escape"}
            errorId={props.errorId}
            value={dialect.escape}
            onCommit={(escape) => apply({ ...dialect, escape })}
          />
          <DialectField
            setting="comment"
            label={t("comment")}
            hint={t("commentHint")}
            disabled={layoutGiven}
            invalid={props.invalidField === "comment"}
            errorId={props.errorId}
            value={dialect.comment}
            onCommit={(comment) => apply({ ...dialect, comment })}
          />
        </>
      )}
      {!props.encodingOnly && (
        <>
      <SettingRow setting="firstLine">
      <label className="check">
        <input
          type="checkbox"
          checked={dialect.noHeader}
          onChange={(e) => apply({ ...dialect, noHeader: e.target.checked })}
        />
        <span>{t("noHeader")}</span>
      </label>
      </SettingRow>
      <SettingRow setting="columnTypes">
        <label className="field">
          <span>{t("settingColumnTypes")}</span>
          <select
            value={props.perColumn ? "perColumn" : dialect.allStrings ? "text" : "detected"}
            onChange={(e) => {
              const allText = e.target.value === "text";
              if (e.target.value === "perColumn") return;
              if (props.onAllTypes) props.onAllTypes(allText);
              else apply({ ...dialect, allStrings: allText });
            }}
          >
            <option value="text">{t("typesEveryText")}</option>
            {props.fixedWidths !== "only" && !layoutGiven && <option value="detected">{t("typesDetected")}</option>}
            {props.perColumn && <option value="perColumn">{t("typesPerColumn")}</option>}
          </select>
        </label>
      </SettingRow>
        </>
      )}
    </>
  );
}
