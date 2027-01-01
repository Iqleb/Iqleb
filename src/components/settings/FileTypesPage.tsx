import { useId } from "react";
import { COLUMN_TYPES_DEFAULTS, COLUMN_TYPE_KEYS, type ColumnTypesDefault } from "../../columnTypes";
import { useT } from "../../hooks/useI18n";
import { Tooltip } from "../controls/Tooltip";
import { Pick } from "./Pick";
import { RoutesTable } from "./RoutesTable";
import type { SettingsControl } from "./SettingsPanel";
import { Switch } from "./Switch";

export function FileTypesPage({ control }: { control: SettingsControl }) {
  const t = useT();
  const id = useId();
  const byTarget = control.columnTypesDefault === "byTarget";
  return (
    <div className="setp">
      <div className="set">
        <span id={`${id}-remember`}>{t("settingsRemember")}</span>
        <Switch checked={control.rememberTargets} labelledBy={`${id}-remember`} onChange={control.setRememberTargets} />
      </div>
      {control.rememberTargets && (
        <RoutesTable
          routes={control.routes}
          onTarget={control.onRouteTarget}
          onRemove={control.onRouteRemove}
          onDrop={control.onRouteOnDrop}
        />
      )}
      <Tooltip label={t("columnTypesTitle")} disabled={!byTarget}>
        <div className="set set--apart">
          <label htmlFor={`${id}-types`}>{t("columnTypesSetting")}</label>
          <Pick>
            <select
              id={`${id}-types`}
              value={control.columnTypesDefault}
              aria-describedby={`${id}-types-where`}
              onChange={(e) => control.setColumnTypesDefault(e.target.value as ColumnTypesDefault)}
            >
              {COLUMN_TYPES_DEFAULTS.map((value) => (
                <option key={value} value={value}>
                  {t(COLUMN_TYPE_KEYS[value])}
                </option>
              ))}
            </select>
          </Pick>
          <p id={`${id}-types-where`} className="set__sub">
            {t("columnTypesWhere")}
            {byTarget && <span className="visually-hidden">{`. ${t("columnTypesTitle")}`}</span>}
          </p>
        </div>
      </Tooltip>
    </div>
  );
}
