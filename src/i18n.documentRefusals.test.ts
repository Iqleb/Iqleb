import { describe, expect, it } from "vitest";
import { errorBody, errorTitle, makeTranslator } from "./i18n";
import { CHECKS, CODES } from "./testing/locales";

const refused = (code: string, stage: string, detail: string, detailTag = "document-refused", path = "C:\\data\\report.docx") => ({
  kind: "document-refused",
  message: `'${path}' was refused during document processing (${code} at ${stage}): ${detail}`,
  fields: { path, code, stage, detail, detailTag },
});

const LOCKED = [
  refused("encrypted", "workbook-preflight", "workbook is password-protected; remove the password and try again", "document-encrypted", "C:\\data\\budget.xlsx"),
  refused("encrypted", "parquet-footer", "the Parquet file is encrypted", "document-encrypted", "C:\\data\\sales.parquet"),
];
const DAMAGED = [
  refused("malformed", "zip-preflight", "the ZIP package is damaged"),
  refused("unsafe-path", "zip-preflight", "package entry '../evil.xml' leaves the package"),
  refused("invalid-input", "markdown-read", "Markdown input holds a NUL byte", "document-refused", "C:\\data\\notes.md"),
];
const NOT_UTF8 = refused("invalid-utf8", "markdown-read", "Markdown input is not valid UTF-8; re-save the file as UTF-8", "document-refused", "C:\\data\\notes.md");
const NO_TABLE = refused("no-table-detected", "pdf-tables", "no table was detected in 3 page(s): 1 hold text, 2 hold only a picture", "document-refused", "C:\\data\\report.pdf");
const NO_TEXT = [
  refused("unsupported-content", "reflow", "the PDF has no text to convert into Markdown; its pages hold only images", "document-refused", "C:\\data\\scan.pdf"),
  refused("unsupported-content", "pdf-text", "no page of the PDF has text, so there is nothing to write", "document-refused", "C:\\data\\scan.pdf"),
];
const QUOTED = [
  refused("unsupported-content", "slide-size", "the page is larger than a slide can be", "document-refused", "C:\\data\\poster.pdf"),
  refused("limit-exceeded", "zip-preflight", "the package declares 9,000 entries"),
  refused("unsupported-feature", "docx-read", "the document uses tracked changes"),
  refused("unsupported-encoding", "html-read", "the page declares the shift_jis encoding"),
  refused("active-content", "docx-read", "the document holds a macro project"),
  refused("external-resource", "docx-read", "the document loads a picture from another file"),
  refused("validation", "reopen", "the written file differs from the source"),
];

describe.each(CODES)("a refused document in %s", (lang) => {
  const t = makeTranslator(lang);
  const { saveWithoutPassword, saveAgain, saveAsUtf8, chooseDocument, scansInWord, encrypted } = CHECKS[lang].says;
  const says = (error: ReturnType<typeof refused>, next: string) => {
    const body = errorBody(t, error);
    expect(body).toContain(error.fields.path);
    expect(body.slice(-next.length)).toBe(next);
    expect(body).not.toBe(error.message);
    expect(body).not.toContain(error.fields.detail);
    expect(body).not.toContain(error.fields.stage);
    expect(body).not.toContain("{");
  };

  it.each(LOCKED)("says how to go on with a locked $fields.stage file", (error) => {
    says(error, saveWithoutPassword);
  });

  it.each(LOCKED)("says in the title that a locked $fields.stage file is encrypted, not that a document was refused", (error) => {
    expect(errorTitle(t, error.kind, error.fields)).toBe(encrypted);
    expect(errorTitle(t, error.kind, { ...error.fields, code: "malformed" })).toBe(t("errorDocumentRefused"));
  });

  it.each(DAMAGED)("says how to go on with a file refused as $fields.code", (error) => {
    says(error, saveAgain);
    expect(errorBody(t, error)).not.toContain(error.fields.code);
  });

  it("asks for UTF-8 when the text is in another encoding", () => {
    says(NOT_UTF8, saveAsUtf8);
  });

  it("names the formats to choose for a PDF without a table", () => {
    says(NO_TABLE, chooseDocument);
  });

  it.each(NO_TEXT)("says that Word keeps the scanned pages of a PDF without text, refused at $fields.stage", (error) => {
    says(error, scansInWord);
  });

  it.each(QUOTED)("quotes the reason of a file refused as $fields.code inside a translated sentence", (error) => {
    const body = errorBody(t, error);
    expect(body).not.toBe(error.message);
    expect(body).toContain(t("errorForeignQuote", { text: error.fields.detail }));
    expect(body).not.toContain(error.fields.code);
    expect(body).not.toContain(error.fields.stage);
  });
});
