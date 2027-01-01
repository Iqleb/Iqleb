import { describe, expect, it } from "vitest";
import { makeTranslator, type Lang } from "./i18n";
import type { DesktopInspection } from "./ipc.generated";
import { planName, planParts, type PlanPart } from "./plan";
import {
  DEFAULT_SAVING,
  RECENT_FOLDERS_MAX,
  folderLabels,
  parseSaving,
  place,
  savingArgs,
  storedSaving,
  withFolder,
} from "./saving";
import { defaults, inspection, picture } from "./testing/inspection";
import { nameHoldsLabel } from "./testing/labelInName";
import { CODES } from "./testing/locales";

const FOLDER = "C:\\Users\\dana\\Field photos (converted)";
const en = makeTranslator("en");
const LANGS = ["en", "ar", "es", "fr"];
const strip = (text: string) => text.replace(/[\u2066-\u2069]/g, "");
const planned = (name: string, over: { replaces?: boolean; renamed?: boolean } = {}) => ({
  path: `${FOLDER}\\${name}`,
  replaces: false,
  renamed: false,
  ...over,
});
const a4: PlanPart[] = [
  { id: "pageSize", text: "A4", said: "A4", set: false },
  { id: "margin", text: "No margin", said: "no margin", set: false },
];
const fixed: PlanPart[] = [{ id: "x", text: "Editable text", said: "Written as editable text, not the page layout", set: false }];

describe("stored saving", () => {
  it("loads a settings file written before the Saving group", () => {
    expect(parseSaving({ target: "parquet", codec: "zstd" })).toEqual(DEFAULT_SAVING);
  });

  it("reads the folder, the rule and the recent folders", () => {
    expect(parseSaving({ saveTo: FOLDER, ifExists: "replace", recentFolders: ["D:\\out", FOLDER] })).toEqual({
      saveTo: FOLDER,
      ifExists: "replace",
      recentFolders: ["D:\\out", FOLDER],
    });
  });

  it("falls back value by value on anything it does not know", () => {
    expect(parseSaving({ saveTo: 7, ifExists: "overwrite", recentFolders: "D:\\out" })).toEqual(DEFAULT_SAVING);
    expect(parseSaving({ saveTo: "", recentFolders: ["D:\\out", 3, "", null, "D:\\out"] })).toEqual({
      ...DEFAULT_SAVING,
      recentFolders: ["D:\\out"],
    });
  });

  it("keeps the chosen folder among the recent ones and the list short", () => {
    const many = Array.from({ length: 9 }, (_, i) => `D:\\out${i}`);
    const loaded = parseSaving({ saveTo: FOLDER, recentFolders: many });
    expect(loaded.recentFolders).toHaveLength(RECENT_FOLDERS_MAX);
    expect(loaded.recentFolders[0]).toBe(FOLDER);
  });

  it("keeps a chosen folder that sits past the end of a long list", () => {
    const many = Array.from({ length: 9 }, (_, i) => `D:\\out${i}`);
    const loaded = parseSaving({ saveTo: "D:\\out7", recentFolders: many });
    expect(loaded.recentFolders).toEqual(["D:\\out7", "D:\\out0", "D:\\out1", "D:\\out2", "D:\\out3"]);
  });

  it("counts a folder once however its end is written", () => {
    expect(parseSaving({ recentFolders: ["D:\\out", "D:\\out\\", "D:\\other"] }).recentFolders).toEqual([
      "D:\\out",
      "D:\\other",
    ]);
  });

  it("writes exactly the three stored keys", () => {
    const saving = { saveTo: FOLDER, ifExists: "replace" as const, recentFolders: [FOLDER] };
    expect(storedSaving(saving)).toEqual(saving);
    expect(parseSaving(storedSaving(saving))).toEqual(saving);
  });
});

describe("choosing a folder", () => {
  it("puts a new folder first and drops the oldest past the limit", () => {
    const full = { ...DEFAULT_SAVING, recentFolders: Array.from({ length: RECENT_FOLDERS_MAX }, (_, i) => `D:\\out${i}`) };
    const next = withFolder(full, FOLDER);
    expect(next.saveTo).toBe(FOLDER);
    expect(next.recentFolders).toEqual([FOLDER, "D:\\out0", "D:\\out1", "D:\\out2", "D:\\out3"]);
  });

  it("leaves the list alone for a recent folder or next to the original", () => {
    const saving = { ...DEFAULT_SAVING, saveTo: FOLDER, recentFolders: ["D:\\out", FOLDER] };
    expect(withFolder(saving, "D:\\out")).toEqual({ ...saving, saveTo: "D:\\out" });
    expect(withFolder(saving, null)).toEqual({ ...saving, saveTo: null });
  });

  it("takes a recent folder for the same folder written with a closing separator", () => {
    const saving = { ...DEFAULT_SAVING, recentFolders: ["D:\\out", FOLDER] };
    expect(withFolder(saving, "D:\\out\\")).toEqual({ ...saving, saveTo: "D:\\out" });
  });
});

describe("recent folders by name", () => {
  it("shows the folder's own name, isolated from the row's direction", () => {
    expect(folderLabels([FOLDER, "D:\\out\\"])).toEqual(["\u2068Field photos (converted)\u2069", "\u2068out\u2069"]);
  });

  it("shows the whole path of folders that share a name", () => {
    expect(folderLabels(["C:\\a\\Photos", "D:\\b\\Photos", "D:\\out"]).map(strip)).toEqual([
      "C:\\a\\Photos",
      "D:\\b\\Photos",
      "out",
    ]);
  });
});

describe("saving arguments", () => {
  it("names no folder next to the original", () => {
    expect(savingArgs(DEFAULT_SAVING)).toEqual({ onExisting: "number" });
  });

  it("carries the chosen folder and the rule", () => {
    expect(savingArgs({ saveTo: FOLDER, ifExists: "replace", recentFolders: [FOLDER] })).toEqual({
      folder: FOLDER,
      onExisting: "replace",
    });
  });
});

describe("destination in the plan line", () => {
  const texts = (lang: Lang, saving = DEFAULT_SAVING, output: Parameters<typeof place>[1] = null) =>
    place(saving, output, makeTranslator(lang)).parts.map((part) => strip(part.text));
  const inFolder = { ...DEFAULT_SAVING, saveTo: FOLDER };

  it("says next to the original in each language", () => {
    expect(LANGS.map((lang) => texts(lang))).toEqual([
      ["Next to the original"],
      ["بجوار الملف الأصلي"],
      ["Junto al original"],
      ["À côté de l’original"],
    ]);
  });

  it("names the chosen folder in each language", () => {
    expect(LANGS.map((lang) => texts(lang, inFolder))).toEqual([
      ["In Field photos (converted)"],
      ["في Field photos (converted)"],
      ["En Field photos (converted)"],
      ["Dans Field photos (converted)"],
    ]);
  });

  it("names the file a conversion replaces in each language, without the hand-set dot", () => {
    const output = planned("scan-0412.pdf", { replaces: true });
    expect(LANGS.map((lang) => texts(lang, DEFAULT_SAVING, output))).toEqual([
      ["Replaces scan-0412.pdf"],
      ["يستبدل scan-0412.pdf"],
      ["Reemplaza scan-0412.pdf"],
      ["Remplace scan-0412.pdf"],
    ]);
    const part = place(DEFAULT_SAVING, output, en).parts[0];
    expect([part.id, part.set, part.strong]).toEqual(["replaces", false, true]);
  });

  it("names a chosen folder after the replaced file, so the folder is cut first", () => {
    expect(texts("en", inFolder, planned("scan-0412.pdf", { replaces: true }))).toEqual(["Replaces scan-0412.pdf", "In Field photos (converted)"]);
  });

  it("explains the replacement in the title of the line, in each language", () => {
    const output = planned("scan-0412.pdf", { replaces: true });
    expect(LANGS.map((lang) => strip(place(DEFAULT_SAVING, output, makeTranslator(lang)).title ?? ""))).toEqual([
      "The older scan-0412.pdf is replaced when the new file is complete",
      "يُستبدل scan-0412.pdf الأقدم عند اكتمال الملف الجديد",
      "El scan-0412.pdf anterior se reemplaza cuando el archivo nuevo está completo",
      "L’ancien scan-0412.pdf est remplacé quand le nouveau fichier est complet",
    ]);
    expect(place(DEFAULT_SAVING, planned("scan-0412.pdf"), en).title).toBeUndefined();
  });

  it("says a folder that was refused in place of the destination", () => {
    const text = "The folder to save in is gone";
    const refused = place(inFolder, null, en, text);
    expect(refused.parts).toEqual([{ id: "refused", text, said: text, set: false, strong: true }]);
    expect(planName(a4, true, en, refused)).toBe("Settings: A4, no margin. The folder to save in is gone. Change them");
  });

  it("names the numbered file in each language", () => {
    const output = planned("scan-0412 (1).pdf", { renamed: true });
    expect(LANGS.map((lang) => texts(lang, DEFAULT_SAVING, output)[1])).toEqual([
      "Saved as scan-0412 (1).pdf",
      "يُحفظ باسم scan-0412 (1).pdf",
      "Se guarda como scan-0412 (1).pdf",
      "Enregistré sous scan-0412 (1).pdf",
    ]);
  });

  it("adds nothing for a free name", () => {
    expect(texts("en", inFolder, planned("scan-0412.pdf"))).toEqual(["In Field photos (converted)"]);
  });

  it("isolates the folder and the file name in Arabic", () => {
    const ar = makeTranslator("ar");
    expect(place(inFolder, null, ar).parts[0].text).toContain("\u2068Field photos (converted)\u2069");
    const replaced = place(inFolder, planned("scan.pdf", { replaces: true }), ar);
    expect(replaced.parts[0].text).toContain("\u2068scan.pdf\u2069");
    expect(replaced.saved).toContain("\u2068Field photos (converted)\u2069");
  });
});

describe("plan line name with a destination", () => {
  const name = (parts: PlanPart[], choosable: boolean, saving = DEFAULT_SAVING, output: Parameters<typeof place>[1] = null) =>
    planName(parts, choosable, en, place(saving, output, en));
  const inFolder = { ...DEFAULT_SAVING, saveTo: FOLDER };

  it("reads the settings, then where the file is saved", () => {
    expect(name(a4, true)).toBe("Settings: A4, no margin, next to the original. Change them");
    expect(name(a4, true, inFolder)).toBe("Settings: A4, no margin, in Field photos (converted). Change them");
  });

  it("says which file is replaced or how the new one is named", () => {
    expect(name(a4, true, DEFAULT_SAVING, planned("scan-0412.pdf", { replaces: true }))).toBe(
      "Settings: A4, no margin. Replaces scan-0412.pdf, next to the original. Change them",
    );
    expect(name(a4, true, inFolder, planned("scan-0412.pdf", { replaces: true }))).toBe(
      "Settings: A4, no margin. Replaces scan-0412.pdf, in Field photos (converted). Change them",
    );
    expect(name(fixed, false, DEFAULT_SAVING, planned("scan-0412.pdf", { replaces: true }))).toBe(
      "Written as editable text, not the page layout. Replaces scan-0412.pdf, next to the original. Change where it is saved",
    );
    expect(name(a4, true, inFolder, planned("scan-0412 (1).pdf", { renamed: true }))).toBe(
      "Settings: A4, no margin, in Field photos (converted), saved as scan-0412 (1).pdf. Change them",
    );
  });

  it.each(CODES)("holds the words the line shows, in the same order, in %s", (lang) => {
    const t = makeTranslator(lang);
    const pdf = { pages: 3, textPreview: "" } as DesktopInspection["pdf"];
    const routes = [
      [{ format: "csv" }, "parquet", { codec: "zstd" }],
      [{ format: "csv" }, "pdf", {}],
      [{ format: "tiff", family: "image", image: picture }, "pdf", { pdf: { ...defaults().pdf, pageSize: "a4" } }],
      [{ format: "pdf", family: "document", pdf }, "docx", {}],
      [{ format: "markdown", family: "document" }, "docx", {}],
      [{ format: "jpeg", family: "image", image: picture }, "webp", { image: { ...defaults().image, lossless: true } }],
      [{ format: "csv" }, "xlsx", {}],
    ] as const;
    const places = [
      place(DEFAULT_SAVING, null, t),
      place(inFolder, null, t),
      place(DEFAULT_SAVING, planned("scan-0412 (1).pdf", { renamed: true }), t),
      place(inFolder, planned("scan-0412 (1).pdf", { renamed: true }), t),
      place(DEFAULT_SAVING, planned("scan-0412.pdf", { replaces: true }), t),
      place(inFolder, planned("scan-0412.pdf", { replaces: true }), t),
      place(inFolder, null, t, t("errorOutputFolderMissing")),
    ];
    for (const [info, target, values] of routes) {
      const parts = planParts({ ...defaults(values), info: inspection(info), target, allFrames: false }, t);
      for (const choosable of [true, false]) {
        for (const where of places) {
          const shown = [...parts, ...where.parts].map((part) => part.text).join(" ");
          const said = planName(parts, choosable, t, where);
          expect(nameHoldsLabel(said, shown), `"${strip(said)}" for "${strip(shown)}"`).toBe(true);
        }
      }
    }
  });

  it("offers a fixed route its one choice, where the file is saved", () => {
    expect(name(fixed, false)).toBe(
      "Written as editable text, not the page layout, next to the original. Change where it is saved",
    );
    expect(name(fixed, false, inFolder)).toBe(
      "Written as editable text, not the page layout, in Field photos (converted). Change where it is saved",
    );
  });

  it("ends a fixed route's name with the destination choice in each language", () => {
    const names = LANGS.map((lang) => {
      const t = makeTranslator(lang);
      return strip(planName(fixed, false, t, place(DEFAULT_SAVING, null, t)));
    });
    expect(names.map((text) => text.split(". ").pop())).toEqual([
      "Change where it is saved",
      "غيّر مكان الحفظ",
      "Cambiar dónde se guarda",
      "Modifier l’emplacement",
    ]);
  });

  it("falls back to the destination alone", () => {
    expect(name([], false)).toBe("Saved next to the original. Change the settings");
    expect(name([], false, inFolder, planned("scan.pdf", { replaces: true }))).toBe(
      "Replaces scan.pdf, in Field photos (converted). Change where it is saved",
    );
  });
});
