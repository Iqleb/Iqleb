import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { useT } from "../../hooks/useI18n";
import { useBinding } from "../../hooks/useKeymap";
import type { TKey } from "../../i18n";
import { PRESET_NAME_MAX } from "../../presets";
import { SETTINGS, SETTING_GROUPS, presetHolds, type SettingId } from "../../settingsRegistry";
import { RowsContext } from "../options/SettingRow";
import { Tooltip } from "../controls/Tooltip";

export type SavePreset = (name: string) => { id: string } | { problem: "empty" | "taken" | "newer" };

const PROBLEMS: Record<"empty" | "taken" | "newer", TKey> = {
  empty: "presetNameEmpty",
  taken: "presetNameTaken",
  newer: "presetsNewer",
};

export function AdjustPopover(props: {
  id?: string;
  from: string;
  to: string;
  label?: string;
  rows: readonly SettingId[];
  set: readonly SettingId[];
  more?: boolean;
  naming?: boolean;
  onReset: () => void;
  onClose: () => void;
  onSavePreset?: SavePreset;
  saving?: ReactNode;
  onAllSettings?: () => void;
  children: ReactNode;
}) {
  const t = useT();
  const root = useRef<HTMLDivElement>(null);
  const nameInput = useRef<HTMLInputElement>(null);
  const binding = useBinding("savePreset");
  const [naming, setNaming] = useState(props.naming === true);
  const [name, setName] = useState("");
  const [said, setSaid] = useState<{ key: TKey; name?: string } | null>(null);
  const saidId = useId();
  const refused = said !== null && said.key !== "presetSaved";
  const route = { from: props.from, to: props.to };
  const handSet = props.set.length > 0;
  const savable = presetHolds(props.set);
  const labels = SETTINGS.flatMap((row) => (props.set.includes(row.id) && "label" in row ? [t(row.label)] : []));
  const groups = SETTING_GROUPS.map(([group, label]) => ({
    label,
    only: SETTINGS.filter((row) => row.group === group && props.rows.includes(row.id)).map((row) => row.id),
  })).filter((group) => group.only.length > 0);

  useEffect(() => {
    const first = root.current?.querySelector<HTMLElement>(".adjust__group select, .adjust__group input");
    (naming ? nameInput.current : (first ?? root.current))?.focus();
  }, [naming]);

  const save = () => {
    const result = props.onSavePreset?.(name);
    if (!result) return;
    if ("problem" in result) return setSaid({ key: PROBLEMS[result.problem] });
    setSaid({ key: "presetSaved", name: name.trim() });
    setNaming(false);
  };

  return (
    <div
      ref={root}
      id={props.id}
      className="adjust"
      role="dialog"
      tabIndex={-1}
      aria-label={props.label ?? t("adjustLabel", route)}
      data-dismissable=""
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.stopPropagation();
        props.onClose();
      }}
    >
      <div className="adjust__head">
        <h2>{props.label ?? t("adjustTitle", route)}</h2>
        {handSet && (
          <Tooltip label={t("adjustResetTitle", { values: labels.join(t("listSeparator")) })}>
            <button
              type="button"
              className="adjust__reset"
              onClick={() => {
                props.onReset();
                root.current?.focus();
              }}
            >
              {t("adjustReset")}
            </button>
          </Tooltip>
        )}
      </div>
      {groups.length === 0 && !props.label && !props.more && (
        <p className="adjust__fixed">{t(props.saving ? "adjustFixedSaving" : "adjustFixed", route)}</p>
      )}
      {groups.map((group) => (
        <div key={group.label} className="adjust__group" role="group" aria-label={t(group.label)}>
          <RowsContext.Provider value={{ only: group.only, set: props.set, titled: true }}>{props.children}</RowsContext.Provider>
        </div>
      ))}
      {props.saving}
      {(props.onSavePreset || props.onAllSettings) && (
        <div className="adjust__foot">
          {props.onAllSettings && (
            <button type="button" className="ghost small" data-all-settings="" onClick={props.onAllSettings}>
              {t("adjustAllSettings")}
            </button>
          )}
          {naming && (
            <label className="field">
              <span>{t("presetName")}</span>
              <input
                ref={nameInput}
                type="text"
                value={name}
                maxLength={PRESET_NAME_MAX}
                aria-invalid={refused || undefined}
                aria-describedby={refused ? saidId : undefined}
                onChange={(e) => {
                  setName(e.target.value);
                  if (refused) setSaid(null);
                }}
                onKeyDown={(e) => {
                  if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
                  e.preventDefault();
                  save();
                }}
              />
            </label>
          )}
          <p id={saidId} className="adjust__said" role="status">
            {said ? t(said.key, said.name === undefined ? undefined : { name: said.name }) : ""}
          </p>
          <span className="bar__grow" />
          {props.onSavePreset && (
            <Tooltip label={t("presetSaveTitle", { format: props.from })}>
              <button
                type="button"
                className="ghost small"
                aria-disabled={!savable || undefined}
                onClick={!savable ? undefined : naming ? save : () => setNaming(true)}
                {...binding}
              >
                <span className="icon icon--adjustments" aria-hidden="true" />
                {t("presetSave")}
              </button>
            </Tooltip>
          )}
        </div>
      )}
    </div>
  );
}
