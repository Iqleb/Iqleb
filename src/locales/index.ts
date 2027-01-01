import calm from "./en/calm.json";
import common from "./en/common.json";
import errorBodies from "./en/errorBodies.json";
import errorDetails from "./en/errorDetails.json";
import errors from "./en/errors.json";
import failures from "./en/failures.json";
import inspect from "./en/inspect.json";
import mediaOptions from "./en/mediaOptions.json";
import noticeTexts from "./en/noticeTexts.json";
import notices from "./en/notices.json";
import panels from "./en/panels.json";
import plan from "./en/plan.json";
import proof from "./en/proof.json";
import docxReasons from "./en/reasons/docx.json";
import epubReasons from "./en/reasons/epub.json";
import epubWriteReasons from "./en/reasons/epubWrite.json";
import htmlReasons from "./en/reasons/html.json";
import htmlWriteReasons from "./en/reasons/htmlWrite.json";
import mailReasons from "./en/reasons/mail.json";
import markdownReasons from "./en/reasons/markdown.json";
import markupReasons from "./en/reasons/markup.json";
import pdfReasons from "./en/reasons/pdf.json";
import rtfReasons from "./en/reasons/rtf.json";
import textReasons from "./en/reasons/text.json";
import saving from "./en/saving.json";
import sessions from "./en/sessions.json";
import settings from "./en/settings.json";
import shell from "./en/shell.json";
import stage from "./en/stage.json";
import table from "./en/table.json";
import terminal from "./en/terminal.json";
import docxTitles from "./en/titles/docx.json";
import epubTitles from "./en/titles/epub.json";
import epubWriteTitles from "./en/titles/epubWrite.json";
import htmlTitles from "./en/titles/html.json";
import htmlWriteTitles from "./en/titles/htmlWrite.json";
import mailTitles from "./en/titles/mail.json";
import markdownTitles from "./en/titles/markdown.json";
import markupTitles from "./en/titles/markup.json";
import pdfTitles from "./en/titles/pdf.json";
import rtfTitles from "./en/titles/rtf.json";
import textTitles from "./en/titles/text.json";

export const en = {
  ...calm,
  ...common,
  ...errorBodies,
  ...errorDetails,
  ...errors,
  ...failures,
  ...inspect,
  ...mediaOptions,
  ...noticeTexts,
  ...notices,
  ...panels,
  ...plan,
  ...proof,
  ...docxReasons,
  ...epubReasons,
  ...epubWriteReasons,
  ...htmlReasons,
  ...htmlWriteReasons,
  ...mailReasons,
  ...markdownReasons,
  ...markupReasons,
  ...pdfReasons,
  ...rtfReasons,
  ...textReasons,
  ...saving,
  ...sessions,
  ...settings,
  ...shell,
  ...stage,
  ...table,
  ...terminal,
  ...docxTitles,
  ...epubTitles,
  ...epubWriteTitles,
  ...htmlTitles,
  ...htmlWriteTitles,
  ...mailTitles,
  ...markdownTitles,
  ...markupTitles,
  ...pdfTitles,
  ...rtfTitles,
  ...textTitles,
};

export type TKey = keyof typeof en;

type Messages = Record<TKey, string>;

type Meta = { label: string; dir: "ltr" | "rtl"; numberTag: string; dateTag: string; fullStop: string; capitalNouns: boolean };

const byLanguage = <T>(modules: Record<string, T>) =>
  Object.entries(modules).map(([path, module]) => [path.split("/")[1], module] as const);

export const LANGUAGES: Record<string, Meta> = Object.fromEntries(
  byLanguage(import.meta.glob<Meta>("./*/meta.json", { eager: true, import: "default" })).sort(
    ([a], [b]) => Number(b === "en") - Number(a === "en") || (a < b ? -1 : 1),
  ),
);

const FILES = byLanguage(
  import.meta.glob<Partial<Messages>>(["./*/**/*.json", "!./en/**", "!./*/meta.json", "!./*/checks.json"], { import: "default" }),
);

export const MESSAGES: Record<string, Messages> = { en };

export async function loadMessages(lang: string): Promise<void> {
  if (Object.hasOwn(MESSAGES, lang)) return;
  const files = await Promise.all(FILES.filter(([code]) => code === lang).map(([, load]) => load()));
  MESSAGES[lang] = Object.assign({}, ...files);
}
