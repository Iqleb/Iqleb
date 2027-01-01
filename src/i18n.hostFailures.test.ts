import { describe, expect, it } from "vitest";
import { makeTranslator } from "./i18n";
import { failureMessage } from "./messages";
import { CHECKS, CODES } from "./testing/locales";

const REASON = "Access is denied. (os error 5)";
const refusedPath = (kind: string, path: string) => ({ kind, message: REASON, fields: { path, detail: REASON, detailTag: "foreign" } });

const FAILURES: { error: { kind: string; message: string; fields: Record<string, string> }; names: string[]; next: "otherWindow" | "checkFolder" | "openFile" | "openFolder" | "enterScale" }[] = [
  {
    error: { kind: "app-file-locked", message: "settings.json is locked by another Iqleb window", fields: { file: "settings.json" } },
    names: ["settings.json"],
    next: "otherWindow",
  },
  { error: refusedPath("app-file-failed", "C:\\data\\Iqleb\\history.json"), names: ["C:\\data\\Iqleb\\history.json"], next: "checkFolder" },
  { error: refusedPath("open-failed", "C:\\data\\orders.parquet"), names: ["C:\\data\\orders.parquet"], next: "openFile" },
  { error: refusedPath("reveal-failed", "C:\\data\\orders.parquet"), names: ["C:\\data\\orders.parquet"], next: "openFolder" },
  {
    error: { kind: "invalid-svg-size", message: "the picture is wider than this build draws; got 'abc'", fields: { given: "abc" } },
    names: ["1.5x", "0.125x", "800w"],
    next: "enterScale",
  },
];

describe.each(CODES)("a failure of the app itself in %s", (lang) => {
  const t = makeTranslator(lang);

  it.each(FAILURES)("$error.kind says what happened and what to do next", ({ error, names, next }) => {
    const { title, body = "" } = failureMessage(error, t);
    expect(title).not.toBe(t("errorInternal"));
    for (const name of names) expect(body).toContain(name);
    const advice = CHECKS[lang].says[next];
    expect(next === "enterScale" ? body : body.slice(-advice.length)).toContain(advice);
    expect(body).not.toBe(error.message);
    expect(body).not.toContain("{");
  });

  it("quotes the system's reason inside the translated sentence", () => {
    for (const { error } of FAILURES.filter(({ error }) => "detail" in error.fields)) {
      expect(failureMessage(error, t).body).toContain(t("errorForeignQuote", { text: REASON }));
    }
  });
});
