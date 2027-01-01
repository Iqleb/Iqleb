import { useT } from "../../hooks/useI18n";
import { errorBody, errorTitle, isCancellation } from "../../i18n";
import type { AppError, ErrorKind } from "../../ipc.generated";
import { errorOffer } from "../../updateOffer";
import { UpdateOffer } from "../controls/UpdateOffer";

export const NEXT_FOCUS = [
  '[data-focus="start"]',
  '[data-focus="file"]',
  '[data-focus="done"]',
  ".panel .primary:not(:disabled)",
  ".panel button:not(:disabled)",
];

export const ERROR_TEXT_ID = "error-text";

type RecoveryAction = "retry" | "choose";

type Recovery = Partial<Record<RecoveryAction, () => void>>;

const RETRY_KINDS: readonly ErrorKind[] = [
  "io",
  "read-failed",
  "write-failed",
  "output-missing",
  "output-name-exhausted",
  "output-reservation-failed",
  "needs-memory",
  "verify-image-mismatch",
  "verify-mismatch",
  "verify-read-failed",
  "operation-in-progress",
  "conversion-running",
];

const CHOOSE_KINDS: readonly ErrorKind[] = [
  "io",
  "read-failed",
  "unsupported-input",
  "unsupported-compressed-input",
  "missing-addon",
  "unsupported-conversion",
  "non-unicode-name",
  "input-is-folder",
  "empty-input",
  "fanout-over-ceiling",
  "invalid-data",
  "decompression-bomb",
  "document-refused",
  "duplicate-column",
  "map-key-collision",
  "schema-too-deep",
  "temporal-out-of-range",
  "value-out-of-range",
  "unsupported-arrow-column",
  "unsupported-parquet-column",
  "excel-cell-length",
  "excel-column-limit",
  "excel-date-out-of-range",
  "excel-row-limit",
  "json-field-limit",
  "json-schema-limit",
  "json-record-limit",
];

export const RECOVERY_KINDS: Record<RecoveryAction, readonly string[]> = {
  retry: RETRY_KINDS,
  choose: CHOOSE_KINDS,
};

const RECOVERY_ORDER: readonly RecoveryAction[] = ["retry", "choose"];

const RECOVERY_LABELS = { retry: "tryAgain", choose: "chooseAnother" } as const;

export function ErrorNotice({
  name,
  error,
  onDismiss,
  recovery = {},
}: {
  name?: string;
  error: AppError;
  onDismiss: () => void;
  recovery?: Recovery;
}) {
  const t = useT();
  const dismiss = () => {
    NEXT_FOCUS.map((selector) => document.querySelector<HTMLElement>(selector)).find(Boolean)?.focus();
    onDismiss();
  };
  if (isCancellation(error)) {
    return (
      <p className="muted status-line" role="status">
        {errorTitle(t, "cancelled")}
      </p>
    );
  }
  const actions = RECOVERY_ORDER.filter(
    (action) => recovery[action] && RECOVERY_KINDS[action].includes(error.kind),
  );
  const title = errorTitle(t, error.kind, error.fields);
  return (
    <div className="error">
      <div id={name === undefined ? ERROR_TEXT_ID : undefined} role="alert" className="error__text">
        <strong>{name === undefined ? title : t("saidUnread", { name, reason: title })}</strong>
        <p>{errorBody(t, error)}</p>
      </div>
      <div className="error__actions">
        {actions.map((action) => (
          <button key={action} type="button" className="ghost small" onClick={recovery[action]}>
            {t(RECOVERY_LABELS[action])}
          </button>
        ))}
        <UpdateOffer offer={errorOffer(error)} className="ghost small" />
        <button type="button" className="ghost small error__dismiss" onClick={dismiss}>
          {t("dismiss")}
        </button>
      </div>
    </div>
  );
}
