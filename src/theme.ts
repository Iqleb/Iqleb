import { getCurrentWindow } from "@tauri-apps/api/window";
import { platform } from "./platform";

export type Theme = "system" | "light" | "dark";

export const THEMES: Theme[] = ["dark", "light", "system"];

const STORAGE_KEY = "iqleb.theme";

export function isTheme(value: unknown): value is Theme {
  return value === "system" || value === "light" || value === "dark";
}

export function storedTheme(): Theme {
  try {
    const value = window.localStorage.getItem(STORAGE_KEY);
    return isTheme(value) ? value : "system";
  } catch {
    return "system";
  }
}

export function applyTheme(theme: Theme) {
  const root = document.documentElement;
  if (theme === "system") root.removeAttribute("data-theme");
  else root.setAttribute("data-theme", theme);
}

export function rememberTheme(theme: Theme) {
  try {
    window.localStorage.setItem(STORAGE_KEY, theme);
  } catch {
    return;
  }
}

export function keepWindowColour() {
  if (platform() !== "linux") return;
  const dark = window.matchMedia?.("(prefers-color-scheme: dark)");
  const paint = async () => {
    try {
      const [red, green, blue] = getComputedStyle(document.body).backgroundColor.match(/\d+/g)!.map(Number);
      await getCurrentWindow().setBackgroundColor([red, green, blue]);
    } catch {
      return;
    }
  };
  void paint();
  dark?.addEventListener("change", paint);
  return () => dark?.removeEventListener("change", paint);
}

export async function setWindowTheme(theme: Theme) {
  try {
    const window = getCurrentWindow();
    await window.setTheme(theme === "system" ? null : theme);
    if (theme !== "system" || platform() !== "linux") return;
    const desktop = await window.theme();
    if (storedTheme() === "system") await window.setTheme(desktop);
  } catch {
    return;
  }
}
