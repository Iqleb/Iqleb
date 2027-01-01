import { useT } from "../../hooks/useI18n";
import { displayName } from "../../names";
import type { Split } from "../../split";
import { SettingRow } from "./SettingRow";

const COLUMN = "column:";
const UNCHOSEN = "unchosen";

const valueOf = (split: Split | null): string =>
  split === null ? "" : split.by === "rows" ? "rows" : split.column === null ? UNCHOSEN : COLUMN + split.column;

const splitOf = (value: string): Split | null =>
  value === "" ? null : value === "rows" ? { by: "rows" } : { by: "column", column: value.slice(COLUMN.length) };

export function SplitField({ split, setSplit, columns, describedBy, invalid, focused }: {
  split: Split | null;
  setSplit: (next: Split | null) => void;
  columns: readonly string[];
  describedBy?: string;
  invalid?: boolean;
  focused?: boolean;
}) {
  const t = useT();
  const chosen = split?.by === "column" ? split.column : undefined;
  return (
    <SettingRow setting="split">
      <label className="field">
        <span>{t("splitSheets")}</span>
        <select
          value={valueOf(split)}
          onChange={(e) => setSplit(splitOf(e.target.value))}
          autoFocus={focused}
          aria-describedby={describedBy}
          aria-invalid={invalid || undefined}
        >
          <option value="">{t("splitOneSheet")}</option>
          <option value="rows">{t("splitWhenFull")}</option>
          {chosen === null && (
            <option value={UNCHOSEN} disabled>
              {t("splitChooseColumn")}
            </option>
          )}
          <optgroup label={t("splitPerValue")}>
            {[...new Set(columns)].map((name) => (
              <option key={name} value={COLUMN + name}>
                {displayName(name)}
              </option>
            ))}
          </optgroup>
        </select>
      </label>
    </SettingRow>
  );
}
