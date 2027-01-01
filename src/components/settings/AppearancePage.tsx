import { useId } from "react";
import { useT } from "../../hooks/useI18n";
import { LANGS, type Lang, type TKey } from "../../i18n";
import { THEMES, type Theme } from "../../theme";
import { Pick } from "./Pick";

export const THEME_KEYS: Record<Theme, TKey> = { system: "themeSystem", light: "themeLight", dark: "themeDark" };

export function AppearancePage({
  theme,
  setTheme,
  lang,
  setLang,
}: {
  theme: Theme;
  setTheme: (theme: Theme) => void;
  lang: Lang;
  setLang: (lang: Lang) => void;
}) {
  const t = useT();
  const themeId = useId();
  const langId = useId();
  return (
    <div className="setp">
      <div className="set">
        <label htmlFor={themeId}>{t("theme")}</label>
        <Pick>
          <select id={themeId} value={theme} onChange={(e) => setTheme(e.target.value as Theme)}>
            {THEMES.map((value) => (
              <option key={value} value={value}>
                {t(THEME_KEYS[value])}
              </option>
            ))}
          </select>
        </Pick>
      </div>
      <div className="set">
        <label htmlFor={langId}>{t("language")}</label>
        <Pick>
          <select id={langId} value={lang} onChange={(e) => setLang(e.target.value as Lang)}>
            {LANGS.map(({ code, label }) => (
              <option key={code} value={code} lang={code}>
                {label}
              </option>
            ))}
          </select>
        </Pick>
      </div>
    </div>
  );
}
