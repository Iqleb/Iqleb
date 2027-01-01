import { isRtl, type Translator } from "./i18n";
import { displayName, isolatedName } from "./names";
import { folderOf } from "./paths";
import { platform } from "./platform";
import { baseName } from "./state";

const TITLE_KEYS = { windows: "showInFolderTitle", linux: "showInFolderTitleLinux", macos: "showInFinderTitle" } as const;

export function showInFolderLabel(t: Translator): string {
  return t(platform() === "macos" ? "showInFinder" : "showInFolder");
}

export function showInFolderTitle(path: string, t: Translator): string {
  return t(TITLE_KEYS[platform()], { folder: displayName(folderOf(path)), name: displayName(baseName(path)) });
}

export function shownName(label: string, t: Translator, isPath = true): string {
  return isolatedName(isPath ? baseName(label) : label, isRtl(t.lang));
}
