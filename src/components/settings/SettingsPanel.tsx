import { useEffect, useId, useRef, useState } from "react";
import type { ColumnTypesDefault } from "../../columnTypes";
import { useT } from "../../hooks/useI18n";
import type { IslandSide, IslandWidths } from "../../hooks/useIslandWidths";
import type { Lang, TKey } from "../../i18n";
import type { FinderMenu } from "../../ipc.generated";
import type { ActionId } from "../../keymap";
import { displayName } from "../../names";
import type { Saving } from "../../saving";
import type { Routes } from "../../targets";
import type { Theme } from "../../theme";
import { SaveToSelect } from "../bar/SaveToSelect";
import { Tooltip } from "../controls/Tooltip";
import { AboutPage } from "../panel/AboutPage";
import { EndPanel } from "../panel/EndPanel";
import { NoticesPage } from "../panel/NoticesPage";
import { PanelPage } from "../panel/PanelPage";
import { AppearancePage } from "./AppearancePage";
import { FileTypesPage } from "./FileTypesPage";
import { FinderMenuRow } from "./FinderMenuRow";
import { KeyboardPage } from "./KeyboardPage";
import { Pick } from "./Pick";
import { PresetsPage, type PresetsControl } from "./PresetsPage";

export type SettingsPage = "root" | "files" | "appearance" | "presets" | "keyboard" | "about" | "notices";

export type SettingsControl = {
  lang: Lang;
  setLang: (lang: Lang) => void;
  theme: Theme;
  setTheme: (theme: Theme) => void;
  rememberTargets: boolean;
  setRememberTargets: (next: boolean) => void;
  routes: Routes;
  onRouteTarget: (from: string, to: string) => void;
  onRouteRemove: (from: string) => void;
  onRouteOnDrop: (from: string, on: boolean) => void;
  columnTypesDefault: ColumnTypesDefault;
  setColumnTypesDefault: (next: ColumnTypesDefault) => void;
  saving: Saving;
  setSaving: (next: Saving) => void;
  onError: (e: unknown) => void;
  finderMenu: FinderMenu | null;
  setFinderMenu: (enabled: boolean) => Promise<void>;
  presets: PresetsControl;
  shortcuts: Record<string, string | null>;
  setShortcut: (action: ActionId, chord: string | null | undefined) => void;
  resetShortcuts: () => void;
  islandWidths: IslandWidths;
  setIslandWidth: (side: IslandSide, width: number, keep: boolean) => void;
  dismissBuildAge?: () => void;
};

const PAGE_TITLES: Record<Exclude<SettingsPage, "root">, TKey> = {
  files: "settingsFileTypes",
  appearance: "settingsAppearance",
  presets: "startPresets",
  keyboard: "settingsKeyboard",
  about: "aboutTitle",
  notices: "aboutNoticesOpen",
};

const CATEGORIES = ["files", "presets", "appearance", "keyboard"] as const;
const CATEGORY_ICONS = { files: "file", presets: "adjustments", appearance: "device-desktop", keyboard: "keyboard" };

function Root({
  control,
  onPage,
  onClearConversions,
}: {
  control: SettingsControl;
  onPage: (page: SettingsPage) => void;
  onClearConversions?: () => void;
}) {
  const t = useT();
  const id = useId();
  const aboutRef = useRef<HTMLButtonElement>(null);
  const clearable = onClearConversions !== undefined;
  const wasClearable = useRef(clearable);
  useEffect(() => {
    const emptied = wasClearable.current && !clearable;
    wasClearable.current = clearable;
    if (emptied && document.activeElement === document.body) aboutRef.current?.focus();
  }, [clearable]);
  const { saving } = control;
  const olderFile = t(saving.ifExists === "replace" ? "ifExistsReplaceTitle" : "ifExistsNumberTitle");
  const [saveToFailed, setSaveToFailed] = useState(false);
  return (
    <>
      <div className="setlead">
        <label htmlFor={`${id}-save`}>{t("saveTo")}</label>
        <Pick>
          <SaveToSelect
            id={`${id}-save`}
            saving={saving}
            describedBy={saving.saveTo === null ? undefined : `${id}-save-path`}
            onChange={control.setSaving}
            onFailed={setSaveToFailed}
          />
        </Pick>
        {saving.saveTo !== null && (
          <p id={`${id}-save-path`} className="set__sub" dir="ltr">
            {displayName(saving.saveTo)}
          </p>
        )}
        <p className="set__sub" role="status">
          {saveToFailed && t("saveToFailed")}
        </p>
      </div>
      <Tooltip label={olderFile}>
        <div className="setlead">
          <label htmlFor={`${id}-exists`}>{t("ifExists")}</label>
          <Pick>
            <select
              id={`${id}-exists`}
              value={saving.ifExists}
              aria-description={olderFile}
              onChange={(e) => control.setSaving({ ...saving, ifExists: e.target.value === "replace" ? "replace" : "number" })}
            >
              <option value="number">{t("ifExistsNumber")}</option>
              <option value="replace">{t("ifExistsReplace")}</option>
            </select>
          </Pick>
        </div>
      </Tooltip>
      {control.finderMenu && <FinderMenuRow menu={control.finderMenu} onChange={control.setFinderMenu} />}
      <nav className="setnav setnav--pages" aria-label={t("settingsMore")}>
        {CATEGORIES.map((page) => (
          <button key={page} type="button" className="setnav__row" data-nav={page} onClick={() => onPage(page)}>
            <span className={`icon icon--${CATEGORY_ICONS[page]}`} aria-hidden="true" />
            <span>{t(PAGE_TITLES[page])}</span>
            <span className="icon icon--chevron-right" aria-hidden="true" />
          </button>
        ))}
      </nav>
      <div className="setfoot">
        <button ref={aboutRef} type="button" className="small ghost" data-nav="about" onClick={() => onPage("about")}>
          {t("aboutTitle")}
        </button>
        {onClearConversions && (
          <button type="button" className="small ghost" data-menu="clear-conversions" onClick={onClearConversions}>
            {t("clearConversions")}
          </button>
        )}
      </div>
    </>
  );
}

export function SettingsPanel({
  page,
  onPage,
  onClose,
  onClearConversions,
  control,
}: {
  page: SettingsPage;
  onPage: (page: SettingsPage) => void;
  onClose: () => void;
  onClearConversions?: () => void;
  control: SettingsControl;
}) {
  const t = useT();
  const [left, setLeft] = useState<SettingsPage | null>(null);
  const go = (next: SettingsPage) => {
    setLeft(page);
    onPage(next);
  };
  const back =
    page === "root"
      ? undefined
      : page === "notices"
        ? { label: t("aboutBack"), text: t("aboutTitle"), onBack: () => go("about") }
        : { label: t("settingsBack"), text: t("settings"), onBack: () => go("root") };
  const title = page === "root" ? t("settings") : t(PAGE_TITLES[page]);
  return (
    <EndPanel label={page === "root" ? title : t("settingsPage", { page: title })}>
      <PanelPage
        key={page}
        title={title}
        back={back}
        closeLabel={t("settingsClose")}
        onClose={onClose}
        focus={page === "about" && left !== "notices" ? "back" : left}
      >
        {page === "root" && <Root control={control} onPage={go} onClearConversions={onClearConversions} />}
        {page === "files" && <FileTypesPage control={control} />}
        {page === "appearance" && (
          <AppearancePage theme={control.theme} setTheme={control.setTheme} lang={control.lang} setLang={control.setLang} />
        )}
        {page === "presets" && <PresetsPage {...control.presets} />}
        {page === "keyboard" && (
          <KeyboardPage overrides={control.shortcuts} onSet={control.setShortcut} onResetAll={control.resetShortcuts} />
        )}
        {page === "about" && <AboutPage onNotices={() => go("notices")} onDismissBuildAge={control.dismissBuildAge} />}
        {page === "notices" && <NoticesPage />}
      </PanelPage>
    </EndPanel>
  );
}
