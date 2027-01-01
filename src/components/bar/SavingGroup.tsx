import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { useCut } from "../../hooks/useCut";
import { useT } from "../../hooks/useI18n";
import type { PlannedOutput } from "../../ipc.generated";
import { errorTitle } from "../../i18n";
import type { Saving } from "../../saving";
import type { SettingId } from "../../settingsRegistry";
import { displayName } from "../../names";
import { shownName } from "../../shownName";
import { baseName } from "../../state";
import { Tooltip } from "../controls/Tooltip";
import { RowsContext, SettingRow } from "../options/SettingRow";
import { SaveToSelect } from "./SaveToSelect";

const ROWS: { only: readonly SettingId[]; set: readonly SettingId[] } = { only: ["saveTo", "ifExists"], set: [] };

export type SavingControl = {
  saving: Saving;
  planned: PlannedOutput | null;
  refused?: string | null;
  onChange: (next: Saving) => void;
  extra?: ReactNode;
};

export function SavingGroup({ saving, planned, refused, onChange, extra, current }: SavingControl & { current?: SettingId | null }) {
  const t = useT();
  const pathId = useId();
  const [folder, cut] = useCut<HTMLSpanElement>();
  const [failed, setFailed] = useState(false);
  const said = useRef<HTMLParagraphElement>(null);
  useEffect(() => {
    if (failed) said.current?.scrollIntoView?.({ block: "nearest" });
  }, [failed]);
  const shown = planned?.path ?? saving.saveTo;
  const tail = shown === null ? "" : baseName(shown);
  return (
    <div className="adjust__group" role="group" aria-label={t("groupSaving")}>
      <RowsContext.Provider value={current === undefined ? ROWS : { ...ROWS, current }}>
        <SettingRow setting="saveTo">
          <label className="field" onChange={() => setFailed(false)}>
            <span>{t("saveTo")}</span>
            <SaveToSelect
              saving={saving}
              describedBy={shown === null ? undefined : pathId}
              onChange={onChange}
              onFailed={setFailed}
            />
          </label>
          {shown !== null && (
            <Tooltip label={shownName(shown, t, false)} disabled={!cut}>
              <p id={pathId} className="adjust__path" dir="ltr" tabIndex={cut ? 0 : undefined}>
                <span ref={folder}>{displayName(shown.slice(0, shown.length - tail.length))}</span>
                <bdi>{displayName(tail)}</bdi>
              </p>
            </Tooltip>
          )}
          <p ref={said} className="adjust__said" role="status">
            {failed ? t("saveToFailed") : refused ? errorTitle(t, refused) : ""}
          </p>
        </SettingRow>
        <SettingRow setting="ifExists" hint={t(saving.ifExists === "replace" ? "ifExistsReplaceTitle" : "ifExistsNumberTitle")}>
          <label className="field">
            <span>{t("ifExists")}</span>
            <select
              value={saving.ifExists}
              onChange={(e) => onChange({ ...saving, ifExists: e.target.value === "replace" ? "replace" : "number" })}
            >
              <option value="number">{t("ifExistsNumber")}</option>
              <option value="replace">{t("ifExistsReplace")}</option>
            </select>
          </label>
        </SettingRow>
      </RowsContext.Provider>
      {extra}
    </div>
  );
}
