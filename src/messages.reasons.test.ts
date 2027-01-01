import { describe, expect, it } from "vitest";
import { LANGS, MESSAGES, makeTranslator, pluralForms, type Lang } from "./i18n";
import type { Diagnostic, DiagnosticReason } from "./ipc.generated";
import { diagnosticMessages, reasonKey } from "./messages";

const LRI = "⁦";
const PDI = "⁩";

function diagnostic(reason: DiagnosticReason | undefined, over: Partial<Diagnostic> = {}): Diagnostic {
  return {
    code: "unsupported-content",
    severity: "warning",
    location: { packagePart: null, page: null, slide: null, object: null },
    construct: "control character U+000B",
    action: "omitted",
    fidelityImpact: "partial-content",
    message: "2 occurrences of U+000B were removed because XML 1.0 cannot carry it; the first is at line 3, column 4.",
    reason,
    ...over,
  };
}

const atLine: DiagnosticReason = {
  id: "text-control-removed-at-line",
  params: { codePoint: "U+000B", count: 2, line: 3, column: 4 },
};

function detailsIn(lang: Lang, item: Diagnostic): string[] {
  return diagnosticMessages([item], makeTranslator(lang))[0].details ?? [];
}

describe("diagnostic reasons", () => {
  it("renders the English sentence the engine wrote", () => {
    expect(detailsIn("en", diagnostic(atLine))).toEqual([`${diagnostic(atLine).construct}: ${diagnostic(atLine).message}`]);
  });

  it.each([
    ["es", "carácter de control U+000B", "línea 3, columna 4"],
    ["fr", "caractère de contrôle U+000B", "ligne 3, colonne 4"],
    ["ar", "محرف تحكم", "السطر 3"],
  ] as const)("renders the %s sentence", (lang, construct, position) => {
    const [text] = detailsIn(lang, diagnostic(atLine));
    expect(text).toContain(construct);
    expect(text).toContain(position);
    expect(text).not.toContain("were removed");
    expect(text).not.toContain("{");
  });

  it("keeps the page prefix in front of the translated sentence", () => {
    const [text] = detailsIn("fr", diagnostic(atLine, { location: { packagePart: null, page: 7, slide: null, object: null } }));
    expect(text.startsWith("Page 7 · caractère de contrôle")).toBe(true);
  });

  it("isolates Latin code points inside Arabic text and formats numbers with Latin digits", () => {
    const [text] = detailsIn("ar", diagnostic(atLine));
    expect(text).toContain(`${LRI}U+000B${PDI}`);
    expect(text).toMatch(/السطر 3/);
    expect(text).not.toMatch(/[٠-٩]/);
  });

  it("groups large counts with the locale separator", () => {
    const big: DiagnosticReason = { id: "text-control-removed", params: { codePoint: "U+0001", count: 12345 } };
    expect(detailsIn("en", diagnostic(big))[0]).toContain("12,345 occurrences");
    expect(detailsIn("fr", diagnostic(big))[0]).toMatch(/12\s?345/);
  });

  it("falls back to the English construct and message for an unknown id", () => {
    const unknown = diagnostic({ id: "future-reason-id", params: { count: 1 } });
    for (const { code } of LANGS) expect(detailsIn(code, unknown)).toEqual([`${unknown.construct}: ${unknown.message}`]);
  });

  it("falls back when the diagnostic carries no reason", () => {
    const plain = diagnostic(undefined);
    expect(detailsIn("es", plain)).toEqual([`${plain.construct}: ${plain.message}`]);
  });

  it("falls back when a parameter the sentence needs is missing", () => {
    const missing = diagnostic({ id: atLine.id, params: { codePoint: "U+000B", count: 2, line: 3 } });
    expect(detailsIn("es", missing)).toEqual([`${missing.construct}: ${missing.message}`]);
  });

  it("falls back when a plural sentence gets a non-numeric count", () => {
    const wrong = diagnostic({ id: atLine.id, params: { ...atLine.params, count: "2" } });
    expect(detailsIn("es", wrong)).toEqual([`${wrong.construct}: ${wrong.message}`]);
  });

  it("ignores parameters the sentence does not use", () => {
    const extra = diagnostic({ id: "text-headers-footers-omitted", params: { surplus: 9 } });
    expect(detailsIn("es", extra)[0]).toBe(MESSAGES.es.reasonTextHeadersFootersOmitted);
  });

  it("names reason keys from kebab ids", () => {
    expect(reasonKey("text-control-removed-at-line")).toBe("reasonTextControlRemovedAtLine");
  });
});

it("declares every plural form its locale needs when a sentence of any key has plural forms", () => {
  for (const { code } of LANGS) {
    const needed = [...new Intl.PluralRules(code).resolvedOptions().pluralCategories].sort();
    for (const [key, text] of Object.entries(MESSAGES[code])) {
      if (!text.includes("|")) continue;
      const forms = pluralForms(text);
      expect(forms, `${code} ${key}`).not.toBeNull();
      expect([...forms!.keys()].sort(), `${code} ${key}`).toEqual(needed);
    }
  }
});
