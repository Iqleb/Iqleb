import type { Translator } from "./i18n";
import type { ExistingRule, PlannedOutput, SavingArgs } from "./ipc.generated";
import { displayName } from "./names";
import type { Place, PlanPart } from "./plan";
import { baseName } from "./state";

export type Saving = { saveTo: string | null; ifExists: ExistingRule; recentFolders: string[] };

export const RECENT_FOLDERS_MAX = 5;
export const DEFAULT_SAVING: Saving = { saveTo: null, ifExists: "number", recentFolders: [] };

const trimmed = (folder: string) => folder.replace(/[\\/]+$/, "");
const same = (a: string, b: string) => trimmed(a) === trimmed(b);
const recent = (folders: readonly string[]) =>
  folders.filter((folder, i) => folders.findIndex((other) => same(other, folder)) === i).slice(0, RECENT_FOLDERS_MAX);
const folderName = (folder: string) => displayName(baseName(trimmed(folder)) || folder);

export function folderLabels(folders: readonly string[]): string[] {
  const names = folders.map(folderName);
  return names.map((name, i) => `\u2068${names.indexOf(name) === names.lastIndexOf(name) ? name : displayName(folders[i])}\u2069`);
}

export function parseSaving(stored: Record<string, unknown>): Saving {
  const saveTo = typeof stored.saveTo === "string" && stored.saveTo !== "" ? stored.saveTo : null;
  const listed = Array.isArray(stored.recentFolders)
    ? stored.recentFolders.filter((folder): folder is string => typeof folder === "string" && folder !== "")
    : [];
  return {
    saveTo,
    ifExists: stored.ifExists === "replace" ? "replace" : "number",
    recentFolders: saveTo === null || recent(listed).includes(saveTo) ? recent(listed) : recent([saveTo, ...listed]),
  };
}

export const storedSaving = ({ saveTo, ifExists, recentFolders }: Saving) => ({ saveTo, ifExists, recentFolders });

export function withFolder(saving: Saving, folder: string | null): Saving {
  if (folder === null) return { ...saving, saveTo: null };
  const known = saving.recentFolders.find((each) => same(each, folder));
  if (known !== undefined) return { ...saving, saveTo: known };
  return { ...saving, saveTo: folder, recentFolders: recent([folder, ...saving.recentFolders]) };
}

export const savingArgs = (saving: Saving): SavingArgs => ({
  ...(saving.saveTo === null ? {} : { folder: saving.saveTo }),
  onExisting: saving.ifExists,
});

export const replaceRule = (t: Translator) => t("paletteChanged", { option: t("ifExists"), value: t("ifExistsReplace") });

export function place(saving: Saving, planned: PlannedOutput | null, t: Translator, refused?: string): Place {
  const strong = (id: string, text: string, saved: string, title?: string): Place => ({
    parts: [{ id, text, said: text, set: false, strong: true }],
    saved,
    changed: true,
    own: true,
    title,
  });
  if (refused !== undefined) return strong("refused", refused, refused);
  const folder = saving.saveTo === null ? null : folderName(saving.saveTo);
  const where = folder === null ? t("planSaved") : t("planSavedIn", { folder });
  const name = planned === null ? "" : displayName(baseName(planned.path));
  const parts: PlanPart[] = [
    {
      id: "saved",
      text: folder === null ? t("planNextToOriginal") : t("planSavedInFolder", { folder }),
      said: where,
      set: false,
    },
  ];
  if (planned?.replaces) {
    const said = folder === null ? t("planSaidReplaces", { name }) : t("planSaidReplacesIn", { name, folder });
    const replaces = strong("replaces", t("planReplaces", { name }), said, t("planReplacesTitle", { name }));
    return folder === null ? replaces : { ...replaces, parts: [...replaces.parts, ...parts] };
  }
  if (planned?.renamed) {
    const text = t("planSavedAs", { name });
    parts.push({ id: "savedAs", text, said: text, set: false });
    return { parts, saved: t("planSaidAs", { saved: where, name }), changed: true };
  }
  return { parts, saved: where, changed: folder !== null };
}
