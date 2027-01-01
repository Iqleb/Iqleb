import { useId, useState } from "react";
import type { ShownFinderMenu } from "../../hooks/useFinderMenu";
import { useT } from "../../hooks/useI18n";
import type { TKey } from "../../i18n";
import type { FinderMenuState } from "../../ipc.generated";
import { Switch } from "./Switch";

const EXPLAINED: Partial<Record<FinderMenuState, TKey>> = {
  moveToApplications: "finderMenuMove",
  otherMenuExists: "finderMenuOther",
};

export function FinderMenuRow({ menu, onChange }: { menu: ShownFinderMenu; onChange: (enabled: boolean) => Promise<void> }) {
  const t = useT();
  const id = useId();
  const [failed, setFailed] = useState(false);
  const missing = !menu.pending && menu.enabled && menu.state === "absent";
  return (
    <div className="set set--apart">
      <span id={`${id}-finder`}>{t("finderMenu")}</span>
      <Switch
        checked={menu.enabled}
        labelledBy={`${id}-finder`}
        describedBy={`${id}-where`}
        onChange={(enabled) => {
          setFailed(false);
          onChange(enabled).catch(() => setFailed(true));
        }}
      />
      <p id={`${id}-where`} className="set__sub">
        {t(EXPLAINED[menu.state] ?? "finderMenuWhere")}
      </p>
      <p className="set__sub" role="status">
        {(failed || missing) && t("finderMenuFailed")}
      </p>
    </div>
  );
}
