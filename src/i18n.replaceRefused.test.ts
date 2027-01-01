import { afterEach, describe, expect, it } from "vitest";
import { errorBody, makeTranslator, MESSAGES, type Lang } from "./i18n";
import { platform, setPlatform } from "./platform";

const inner = "Operation not permitted (os error 1)";
const unix =
  "The existing file can’t be replaced: it may belong to another user in a sticky folder, or be read-only or immutable. Choose another folder under Save to, or remove the file, then try again.";
const windows =
  "The file may be open in another program: close it there, then try again. If it isn’t open, it may be read-only: choose another folder under Save to.";
const error = {
  kind: "write-failed",
  message: `Failed while writing '/tmp/out.json': ${inner}. core advice`,
  fields: {
    path: "/tmp/out.json",
    detail: `${inner}. core advice`,
    detailTag: "output-replace-refused",
    innerMessage: inner,
  },
};

const started = platform();
afterEach(() => setPlatform(started));

describe("a refused replace of an existing output", () => {
  it("tells a Windows user first to close the program that holds the file", () => {
    setPlatform("windows");
    const english = errorBody(makeTranslator("en"), error);
    expect(english).toContain(`“${inner}”`);
    expect(english).toContain(`. ${windows}`);
    expect(english).not.toContain("sticky");
  });

  it.each(["linux", "macos"] as const)("keeps the reasons that are true on %s", (os) => {
    setPlatform(os);
    const english = errorBody(makeTranslator("en"), error);
    expect(english).toContain(`“${inner}”`);
    expect(english).toContain(`. ${unix}`);
    expect(english).not.toContain("another program");
    expect(english).not.toContain("Choose another output directory");
  });

  it.each([
    ["es", "windows", "Puede que el archivo esté abierto en otro programa"],
    ["es", "linux", "No se puede reemplazar el archivo existente"],
    ["fr", "windows", "Le fichier est peut-être ouvert dans un autre programme"],
    ["fr", "linux", "Le fichier existant ne peut pas être remplacé"],
    ["ar", "windows", "قد يكون الملف مفتوحًا في برنامج آخر"],
    ["ar", "linux", "لا يمكن استبدال الملف الموجود"],
  ] as const)("translates the %s advice for %s", (lang, os, phrase) => {
    setPlatform(os);
    const body = errorBody(makeTranslator(lang), error);
    expect(body).toContain(phrase);
    expect(body).not.toContain("core advice");
  });

  it.each(["windows", "linux", "macos"] as const)("names no command-line option on %s in any language", (os) => {
    setPlatform(os);
    for (const lang of Object.keys(MESSAGES) as Lang[]) {
      expect(errorBody(makeTranslator(lang), error), lang).not.toMatch(/--output-dir|(^|[^\p{L}])-o($|[^\p{L}])/u);
    }
  });
});

const coreDetail = `Failed while writing '/tmp/out.docx': ${inner}. The existing file can't be replaced: it may belong to another user in a sticky folder, or be read-only or immutable. Choose another output name or folder (-o or --output-dir on the command line), or remove the file, then try again.`;
const documentError = {
  kind: "document-refused",
  message: `'/tmp/out.docx' was refused during document processing (io at atomic-output): ${coreDetail}`,
  fields: {
    path: "/tmp/out.docx",
    code: "io",
    stage: "atomic-output",
    detail: coreDetail,
    detailTag: "output-replace-refused",
    innerMessage: inner,
  },
};

describe("a refused replace of an existing document", () => {
  it.each([
    ["en", "windows", windows],
    ["en", "linux", unix],
    ["en", "macos", unix],
    ["ar", "windows", "قد يكون الملف مفتوحًا في برنامج آخر"],
    ["ar", "linux", "لا يمكن استبدال الملف الموجود"],
    ["ar", "macos", "لا يمكن استبدال الملف الموجود"],
  ] as const)("translates the %s advice on %s", (lang, os, phrase) => {
    setPlatform(os);
    const body = errorBody(makeTranslator(lang), documentError);
    expect(body).toContain(phrase);
    expect(body).toContain(inner);
    expect(body).not.toMatch(/--output-dir|(^|[^\p{L}])-o($|[^\p{L}])/u);
  });
});
