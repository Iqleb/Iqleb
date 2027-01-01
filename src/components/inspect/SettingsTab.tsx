import { useId, useLayoutEffect, useRef, useState, type ReactNode, type SyntheticEvent } from "react";
import { useT } from "../../hooks/useI18n";
import { SETTINGS, SETTING_GROUPS, isDrawn, type SettingId, type ShownSetting } from "../../settingsRegistry";
import { SavingGroup, type SavingControl } from "../bar/SavingGroup";
import { Segmented } from "./Segmented";
import { RowsContext } from "../options/SettingRow";
import { CommandRow } from "./CommandRow";
import { WhyFooter } from "./WhyFooter";

export type SettingsLevel = "everyday" | "all";

export type SettingsView = {
  from: string;
  to?: string;
  rows: readonly ShownSetting[];
  set: readonly SettingId[];
  options: ReactNode;
  onReset: () => void;
  saving?: SavingControl | false;
};

const SAVING_ROWS = SETTINGS.filter(isDrawn).filter((row) => row.group === "saving");

export function SettingsTab(
  props: SettingsView & {
    level: SettingsLevel;
    onLevel: (level: SettingsLevel) => void;
    find: string;
    onFind: (find: string) => void;
  },
) {
  const t = useT();
  const id = useId();
  const list = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const [why, setWhy] = useState<SettingId | null>(null);
  const [unmatched, setUnmatched] = useState(false);
  const shown = props.rows.filter((row) => props.level === "all" || row.level === "everyday" || props.set.includes(row.id));
  const groups = SETTING_GROUPS.map(([group, label]) => ({
    group,
    label,
    only: shown.filter((row) => row.group === group).map((row) => row.id),
  })).filter((group) => group.only.length > 0);
  const explained = [...props.rows, ...(props.saving ? SAVING_ROWS : [])];
  const query = props.find.trim().toLocaleLowerCase();

  useLayoutEffect(() => {
    let any = false;
    for (const group of list.current?.querySelectorAll<HTMLElement>("[data-group]") ?? []) {
      let some = false;
      for (const row of group.querySelectorAll<HTMLElement>("[data-setting]")) {
        const hit = (row.textContent ?? "").toLocaleLowerCase().includes(query);
        row.hidden = !hit;
        some ||= hit;
        const whyId = `${id}-${row.dataset.setting}`;
        for (const control of row.querySelectorAll("select, input")) {
          const said = control.getAttribute("aria-describedby")?.split(" ") ?? [];
          if (!said.includes(whyId)) control.setAttribute("aria-describedby", [...said, whyId].join(" "));
        }
      }
      group.hidden = !some;
      any ||= some;
    }
    setUnmatched(query !== "" && !any);
  });

  useLayoutEffect(() => {
    list.current?.querySelector(`[data-setting="${why}"] :focus`)?.closest("[data-setting]")?.scrollIntoView?.({ block: "nearest" });
  }, [why]);

  const explain = (event: SyntheticEvent) => {
    const row = (event.target as Element).closest<HTMLElement>("[data-setting]");
    if (row) setWhy(row.dataset.setting as SettingId);
  };

  return (
    <>
      <div className="inspect__tools">
        <span className="inspect__find">
          <span className="icon icon--search" aria-hidden="true" />
          <input
            ref={field}
            type="text"
            autoComplete="off"
            placeholder={t("inspectFind")}
            aria-label={t("inspectFind")}
            value={props.find}
            onChange={(e) => props.onFind(e.target.value)}
          />
        </span>
        <Segmented
          label={t("inspectLevel")}
          items={[
            { value: "everyday", label: t("inspectEveryday") },
            { value: "all", label: t("inspectAll") },
          ]}
          value={props.level}
          onChange={props.onLevel}
        />
      </div>
      <div ref={list} className="inspect__settings" onMouseOver={explain} onFocus={explain}>
        <p className="inspect__caption">
          <span>{props.to ? t("inspectRoute", { from: props.from, to: props.to }) : props.from}</span>
          <span>{t("inspectSettingCount", { count: explained.length })}</span>
          <span>{t("inspectSetCount", { count: props.set.length })}</span>
        </p>
        {props.rows.length === 0 && props.to && (
          <p className="inspect__note">{t(props.saving ? "adjustFixedSaving" : "adjustFixed", { from: props.from, to: props.to })}</p>
        )}
        {groups.map(({ group, label, only }) => (
          <section key={group} className="inspect__group" data-group={group} role="group" aria-labelledby={`${id}-${group}`}>
            <h3 id={`${id}-${group}`}>{t(label)}</h3>
            <RowsContext.Provider value={{ only, set: props.set, current: why, notes: true }}>{props.options}</RowsContext.Provider>
          </section>
        ))}
        {props.saving && (
          <section className="inspect__group" data-group="saving">
            <h3>{t("groupSaving")}</h3>
            <SavingGroup {...props.saving} current={why} />
          </section>
        )}
        <p className={unmatched ? "inspect__note" : "visually-hidden"} role="status">
          {unmatched && t("inspectNoMatch", { query: props.find.trim() })}
        </p>
        {props.set.length > 0 && (
          <button
            type="button"
            className="inspect__reset"
            onClick={() => {
              props.onReset();
              field.current?.focus();
            }}
          >
            {t("inspectResetAll")}
          </button>
        )}
        <div hidden>
          {explained.map((row) => (
            <p key={row.id} id={`${id}-${row.id}`}>
              {t(row.why)}
            </p>
          ))}
        </div>
      </div>
      <WhyFooter row={explained.find((row) => row.id === why) ?? null} />
      <CommandRow />
    </>
  );
}
