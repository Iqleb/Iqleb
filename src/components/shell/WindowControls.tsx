import type { Window } from "@tauri-apps/api/window";
import { useT } from "../../hooks/useI18n";
import { withWindow } from "../../hooks/useWindowState";
import { Tooltip } from "../controls/Tooltip";

export function WindowControls({ maximized }: { maximized: boolean }) {
  const t = useT();
  const control = (name: string, label: string, act: (window: Window) => Promise<unknown>) => (
    <Tooltip label={label}>
      <button
        type="button"
        className={`winbtn winbtn--${name}`}
        aria-label={label}
        tabIndex={-1}
        data-window={name}
        onClick={() => withWindow(act)}
      >
        <span className={`icon icon--window-${name}`} aria-hidden="true" />
      </button>
    </Tooltip>
  );
  return (
    <div className="topbar__window" role="group" aria-label={t("windowGroup")}>
      {control("minimize", t("windowMinimize"), (window) => window.minimize())}
      {maximized
        ? control("restore", t("windowRestore"), (window) => window.toggleMaximize())
        : control("maximize", t("windowMaximize"), (window) => window.toggleMaximize())}
      {control("close", t("close"), (window) => window.close())}
    </div>
  );
}
