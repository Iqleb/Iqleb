import { isLang, isRtl, LANGS, type Lang } from "./i18n";

const STORAGE_KEY = "iqleb.language";

function languageAndScript(tag: string): string {
  const { language, script } = new Intl.Locale(tag).maximize();
  return `${language}-${script}`;
}

function computerLang(): Lang {
  try {
    const wanted = languageAndScript(window.navigator.language);
    return LANGS.find(({ code }) => languageAndScript(code) === wanted)?.code ?? "en";
  } catch {
    return "en";
  }
}

export function storedLang(): Lang {
  try {
    const value = window.localStorage.getItem(STORAGE_KEY);
    return isLang(value) ? value : computerLang();
  } catch {
    return computerLang();
  }
}

export function applyLang(lang: Lang) {
  const root = document.documentElement;
  root.setAttribute("lang", lang);
  root.setAttribute("dir", isRtl(lang) ? "rtl" : "ltr");
}

export function rememberLang(lang: Lang) {
  try {
    window.localStorage.setItem(STORAGE_KEY, lang);
  } catch {
    return;
  }
}
