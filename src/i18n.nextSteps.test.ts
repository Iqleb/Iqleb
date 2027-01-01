import { describe, expect, it } from "vitest";
import { KNOWN_UNSUPPORTED } from "./formats.generated";
import { errorBody, errorTitle, makeTranslator } from "./i18n";
import { CHECKS, CODES } from "./testing/locales";

const params = { name: "Archive", target: "Parquet", count: 3 };

const NEXT_STEPS = [
  ["presetsNewer", "updateIqleb"],
  ["presetsDropped", "savePresetsAgain"],
  ["presetTargetRemoved", "deleteOrSaveNew"],
  ["presetFamilyUnavailable", "choosePreset"],
  ["presetTargetNotOffered", "choosePreset"],
  ["presetOptionsMismatch", "deleteThenSave"],
  ["saveToFailed", "tryFolderAgain"],
  ["kbSystem", "pressAnother"],
] as const;

describe.each(CODES)("a message that refuses something in %s", (lang) => {
  const t = makeTranslator(lang);

  it.each(NEXT_STEPS)("%s says what to do next", (key, next) => {
    const advice = CHECKS[lang].says[next];
    const text = t(key, params);
    expect(["choosePreset", "pressAnother"].includes(next) ? text.slice(-advice.length) : text).toContain(advice);
  });
});

describe("the message for an extension Iqleb does not know", () => {
  it.each(CODES)("names kinds of file and points to the format list in Help, not a few extensions, in %s", (lang) => {
    const t = makeTranslator(lang);
    const body = errorBody(t, { kind: "unsupported-input", message: "m", fields: { name: "notes.xyz" } });
    expect(body).toContain("notes.xyz");
    expect(body).toContain(t("helpTitle"));
    expect(body).not.toMatch(/csv|parquet|\.xlsx/i);
  });
});

describe("the message for a known type Iqleb does not read", () => {
  it.each(CODES.flatMap((lang) => KNOWN_UNSUPPORTED.map((known) => [known.name, lang, known] as const)))("gives the reason for %s in %s", (format, lang, known) => {
    const t = makeTranslator(lang);
    const fields = { name: `sample.${known.extensions[0]}` };
    const reasons = { patent: "refusalPatent", "no-specification": "refusalNoSpecification", "no-qualifying-engine": "refusalNoEngine", "would-edit-content": "refusalWouldEdit" } as const;
    expect(errorTitle(t, "unsupported-input", fields)).toBe(t("refusalTitle", { format }));
    expect(errorBody(t, { kind: "unsupported-input", message: "m", fields })).toBe(t(reasons[known.reason], { format }));
  });
});

describe("the message for a new file that can't be created", () => {
  it.each(CODES)("offers another folder under Save to and does not claim where every file goes, in %s", (lang) => {
    const t = makeTranslator(lang);
    const fields = { path: "D:\\rodata.parquet", detail: "Access is denied. (os error 5)", detailTag: "foreign" };
    const body = errorBody(t, { kind: "output-reservation-failed", message: "m", fields });
    expect(body).toContain(t("saveTo"));
    expect(body).not.toContain("Iqleb");
  });
});

describe("the words for a preset", () => {
  it("are one word in Arabic and one verb for Rename in Spanish", () => {
    expect(makeTranslator("ar")("presetsEmpty")).toContain("إعدادات مسبقة");
    const es = makeTranslator("es");
    expect(es("presetRenameNamed", { name: "Archive" })).toBe(`${es("presetRename")} Archive`);
  });
});
