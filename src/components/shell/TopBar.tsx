import { useCut } from "../../hooks/useCut";
import { useT } from "../../hooks/useI18n";
import { useBinding } from "../../hooks/useKeymap";
import { platform } from "../../platform";
import { Logo } from "./Logo";
import { Tooltip } from "../controls/Tooltip";
import { WindowControls } from "./WindowControls";

export function TopBar({
  maximized,
  onStart,
  onNew,
  conversions = null,
  onSearch,
  help,
  settings,
}: {
  maximized: boolean;
  onStart: () => void;
  onNew: (() => void) | null;
  conversions?: { open: boolean; onToggle: () => void } | null;
  onSearch: () => void;
  help: { open: boolean; onToggle: () => void };
  settings: { open: boolean; onToggle: () => void };
}) {
  const t = useT();
  const newBinding = useBinding("newConversion");
  const helpBinding = useBinding("help");
  const searchBinding = useBinding("search");
  const conversionsBinding = useBinding("toggleConversions");
  const settingsBinding = useBinding("settings");
  const [searchText, cut] = useCut<HTMLSpanElement>();
  return (
    <header className="topbar" data-region="topbar" data-tauri-drag-region="">
      <Tooltip label={t("startScreen")}>
        <button type="button" className="topbar__logo" aria-label={t("startScreenName")} onClick={onStart}>
          <Logo size={16} />
        </button>
      </Tooltip>
      {conversions && (
        <Tooltip label={t("conversions")}>
          <button
            type="button"
            className="iconbtn"
            aria-label={t("conversions")}
            aria-pressed={conversions.open}
            onClick={conversions.onToggle}
            {...conversionsBinding}
          >
            <span className="icon icon--layout-sidebar" aria-hidden="true" />
          </button>
        </Tooltip>
      )}
      {onNew && (
        <Tooltip label={t("newConversion")}>
          <button
            type="button"
            className="iconbtn topbar__new"
            aria-label={t("newConversion")}
            onClick={onNew}
            {...newBinding}
          >
            <span className="icon icon--plus" aria-hidden="true" />
          </button>
        </Tooltip>
      )}
      <Tooltip label={t("searchPlaceholder")} disabled={!cut}>
        <button type="button" className="topbar__search" aria-haspopup="dialog" onClick={onSearch} {...searchBinding}>
          <span className="icon icon--search" aria-hidden="true" />
          <span ref={searchText}>{t("searchPlaceholder")}</span>
        </button>
      </Tooltip>
      <span className="topbar__drag" data-tauri-drag-region="" />
      <Tooltip label={t("searchPlaceholder")}>
        <button
          type="button"
          className="iconbtn topbar__search-icon"
          aria-label={t("searchPlaceholder")}
          aria-haspopup="dialog"
          onClick={onSearch}
          {...searchBinding}
        >
          <span className="icon icon--search" aria-hidden="true" />
        </button>
      </Tooltip>
      <Tooltip label={t("help")}>
        <button
          type="button"
          className="iconbtn"
          aria-label={t("help")}
          aria-pressed={help.open}
          onClick={help.onToggle}
          {...helpBinding}
        >
          <span className="icon icon--help" aria-hidden="true" />
        </button>
      </Tooltip>
      <Tooltip label={t("settings")}>
        <button
          type="button"
          className="iconbtn"
          aria-label={t("settings")}
          aria-pressed={settings.open}
          onClick={settings.onToggle}
          {...settingsBinding}
        >
          <span className="icon icon--settings" aria-hidden="true" />
        </button>
      </Tooltip>
      {platform() !== "macos" && <WindowControls maximized={maximized} />}
    </header>
  );
}
