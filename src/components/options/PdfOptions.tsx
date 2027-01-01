import { useT } from "../../hooks/useI18n";
import type { PdfPageEstimateState } from "../../hooks/usePdfPageEstimate";
import { errorBody, type TKey } from "../../i18n";
import { PDF_MARGIN_MAX_MM, clampPdfMargin } from "../../formats";
import {
  PDF_ORIENTATIONS,
  PDF_PAGE_SIZES,
  PDF_SHEET_MODES,
  isPdfOrientation,
  isPdfPageSize,
  isPdfSheetMode,
  type PdfOptions as PdfOptionsValue,
  type PdfOrientation,
  type PdfPageSize,
  type PdfSheetMode,
} from "../../state";
import { SettingNote, SettingRow, SettingSelect } from "./SettingRow";

const PAGE_SIZE_LABELS: Record<PdfPageSize, TKey> = {
  original: "pdfPageSizeOriginal",
  a4: "pdfPageSizeA4",
  letter: "pdfPageSizeLetter",
};

const ORIENTATION_LABELS: Record<PdfOrientation, TKey> = {
  auto: "pdfOrientationAuto",
  portrait: "pdfOrientationPortrait",
  landscape: "pdfOrientationLandscape",
};

const SHEET_MODE_LABELS: Record<PdfSheetMode, TKey> = {
  combined: "pdfSheetsCombined",
  separate: "pdfSheetsSeparate",
};

export function PdfOptions(props: {
  options: PdfOptionsValue;
  setOptions: (next: PdfOptionsValue) => void;
  tables?: boolean;
  pictures?: boolean;
  sheets?: boolean;
  estimate?: PdfPageEstimateState | null;
}) {
  const t = useT();
  const { options, setOptions } = props;
  const onPaper = props.tables && !props.pictures;
  const sizes = onPaper ? PDF_PAGE_SIZES.filter((size) => size !== "original") : PDF_PAGE_SIZES;
  return (
    <>
      <SettingSelect
        setting="pageSize"
        label={t("pdfPageSize")}
        value={options.pageSize}
        options={sizes.map((value) => ({ value, text: t(PAGE_SIZE_LABELS[value]) }))}
        onChange={(value) => {
          if (onPaper && value === "a4") setOptions({ ...options, pageSize: "original" });
          else if (isPdfPageSize(value)) setOptions({ ...options, pageSize: value });
        }}
      />

      <SettingRow setting="margin">
      <label className="field">
        <span>{t("pdfMargin", { max: PDF_MARGIN_MAX_MM })}</span>
        <input
          type="number"
          min={0}
          max={PDF_MARGIN_MAX_MM}
          step={1}
          value={options.marginMm}
          onChange={(e) => setOptions({ ...options, marginMm: clampPdfMargin(e.target.value) })}
        />
      </label>
      </SettingRow>

      {props.tables && (
        <>
          <SettingSelect
            setting="orientation"
            label={t("pdfOrientation")}
            value={options.orientation}
            options={PDF_ORIENTATIONS.map((value) => ({ value, text: t(ORIENTATION_LABELS[value]) }))}
            onChange={(value) => {
              if (isPdfOrientation(value)) setOptions({ ...options, orientation: value });
            }}
          />

          <SettingRow setting="repeatHeader">
          <label className="check">
            <input
              type="checkbox"
              checked={options.repeatHeader}
              onChange={(e) => setOptions({ ...options, repeatHeader: e.target.checked })}
            />
            <span>{t("pdfRepeatHeader")}</span>
          </label>
          </SettingRow>
        </>
      )}

      {props.sheets && (
        <SettingSelect
          setting="pdfSheets"
          label={t("pdfSheets")}
          value={options.sheets}
          options={PDF_SHEET_MODES.map((value) => ({ value, text: t(SHEET_MODE_LABELS[value]) }))}
          onChange={(value) => {
            if (isPdfSheetMode(value)) setOptions({ ...options, sheets: value });
          }}
        />
      )}

      <SettingNote beside="pageSize">
      {props.estimate && (
        <p className="muted" role="status">
          {props.estimate.status === "pending"
            ? t("pdfPagesCounting")
            : props.estimate.status === "ready"
              ? t("pdfPagesEstimate", { count: props.estimate.pages, max: props.estimate.maxPages })
              : errorBody(t, props.estimate.error)}
        </p>
      )}
      </SettingNote>
    </>
  );
}
