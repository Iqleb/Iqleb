import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render } from "@testing-library/react";
import { Notices } from "./Notices";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import { railMessages, type Message } from "../../messages";
import type { DesktopInspection, Diagnostic } from "../../ipc.generated";
import { CODES } from "../../testing/locales";
import { inspection } from "../../testing/inspection";

afterEach(cleanup);

const SENTENCE = "This page has no text, so it adds nothing to the plain-text output, and Iqleb does not offer OCR for it.";

function diagnostic(page: number, action: Diagnostic["action"]): Diagnostic {
  return {
    code: "unsupported-content",
    severity: "warning",
    location: { packagePart: null, page, slide: null, object: null },
    construct: "page without text",
    action,
    fidelityImpact: action === "rasterized" ? "non-editable-fallback" : "partial-content",
    message: SENTENCE,
  };
}

function fileInfo(count: number): DesktopInspection {
  const pages = Array.from({ length: count }, (_, i) => i + 1);
  return inspection({
    format: "pdf",
    family: "document",
    pdf: {
      pages: count,
      positionedText: 0,
      tables: 0,
      images: 0,
      imageFallbackPages: count,
      textPreview: "",
      diagnostics: [...pages.map((page) => diagnostic(page, "rasterized")), ...pages.map((page) => diagnostic(page, "omitted"))],
    },
  });
}

function rows(lang: Lang, message: Message): string[] {
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <Notices messages={[message]} />
    </I18nContext.Provider>,
  );
  return [...document.querySelectorAll(".notice__details li")].map((li) => li.textContent ?? "");
}

function notice(lang: Lang, count: number, id: string): Message {
  const message = railMessages(fileInfo(count), "pdf", false, makeTranslator(lang)).find((found) => found.id === id);
  expect(message).toBeDefined();
  return message!;
}

const sentences = (lang: Lang, from: number, to: number) => {
  const t = makeTranslator(lang);
  return Array.from({ length: to - from + 1 }, (_, i) => `${t("detailPage", { page: from + i })} · page without text: ${SENTENCE}`);
};

describe.each<Lang>(CODES)("diagnostic Details in %s", (lang) => {
  const t = makeTranslator(lang);

  it.each(["diagnostic-omitted", "pdf-scanned"])("shows 12 whole sentences of 5,000 and one more line in %s", (id) => {
    const shown = rows(lang, notice(lang, 5000, id));
    expect(shown).toHaveLength(13);
    expect(shown.slice(0, 12)).toEqual(sentences(lang, 1, 12));
    expect(shown.at(-1)).toBe(t("noticeDetailsMore", { count: 4988 }));
  });
});
