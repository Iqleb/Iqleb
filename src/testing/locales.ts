import { LANGS } from "../i18n";

type Checks = {
  duplicateColumn: string;
  englishWords: string[];
  fixedCount: string[];
  leftOutPhrases: string[];
  notConfirmed: string;
  raggedRow: { oneField: string; twoFields: string; shortFix: string; longFix: string };
  readFromOriginal: string;
  recordLimit: string;
  sameAsEnglish: string[];
  savedNothing: { retired: string; stopped: string; sentence: string };
  says: {
    byDefault: string;
    checkFolder: string;
    chooseDocument: string;
    choosePreset: string;
    comicFiles: string[];
    converted: string;
    deleteOrSaveNew: string;
    deleteThenSave: string;
    eachKind: string;
    encrypted: string;
    enterScale: string;
    mapItems: string[];
    openFile: string;
    openFolder: string;
    otherWindow: string;
    pressAnother: string;
    saveAgain: string;
    saveAsUtf8: string;
    savePresetsAgain: string;
    saveWithoutPassword: string;
    scansInWord: string;
    target: string;
    tryFolderAgain: string;
    updateIqleb: string;
    warningColour: string;
    warningMark: string;
  };
  shownValues: string;
  sideWords: string;
  tryAgainThenRestart: string;
  wholeFile: string;
};

export const CODES = LANGS.map(({ code }) => code);

export const TRANSLATED = CODES.filter((code) => code !== "en");

export const CHECKS: Record<string, Checks> = Object.fromEntries(
  Object.entries(import.meta.glob<Checks>("../locales/*/checks.json", { eager: true, import: "default" })).map(([path, checks]) => [
    path.split("/")[2],
    checks,
  ]),
);

export const namesSide = (lang: string) => new RegExp(`${CHECKS.en.sideWords}|${CHECKS[lang].sideWords}`, "i");
