import { describe, expect, it } from "vitest";
import { errorBody, errorTitle, LANGS, makeTranslator, toAppError } from "./i18n";
import { ERROR_KINDS } from "./ipc.generated";
import { failureMessage } from "./messages";
import { CHECKS } from "./testing/locales";

const hostError = (detail: string) => ({ kind: "internal", message: detail, fields: { detail } });

describe("an internal error raised by the host", () => {
  it.each(LANGS.map(({ code }) => code))("says what happened and what to do next in %s", (lang) => {
    const t = makeTranslator(lang);
    for (const detail of ["task 12 panicked: JoinError::Panic", "the converter crashed on this file"]) {
      const { title, body } = failureMessage(hostError(detail), t);
      expect(title).toBe(t("errorInternal"));
      expect(body).toBe(t("errorBodyInternal"));
      expect(body).toMatch(new RegExp(CHECKS[lang].tryAgainThenRestart, "i"));
      expect(body).not.toContain(detail);
    }
  });

  it.each(LANGS.map(({ code }) => code))("says the same in %s when the host refuses a request the window should never send", (lang) => {
    const t = makeTranslator(lang);
    const guards = ERROR_KINDS.filter((kind) => kind !== "internal" && errorTitle(t, kind) === t("errorInternal"));
    expect(guards).toContain("forbidden");
    for (const kind of guards) {
      const said = errorBody(t, { kind, message: "that path wasn't produced by this session", fields: { given: "abc" } });
      expect(said, kind).toBe(t("errorBodyInternal"));
    }
  });

  it("does not read a cause into the words of its detail", () => {
    const t = makeTranslator("en");
    expect(errorBody(t, hostError("a raster size is a scale such as 2x or 1.5x; got 'abc'"))).toBe(t("errorBodyInternal"));
  });

  it("keeps a reason that carries no host detail", () => {
    const reason = "the window is closing";
    expect(errorBody(makeTranslator("en"), { kind: "internal", message: reason, fields: {} })).toBe(reason);
    expect(errorBody(makeTranslator("en"), toAppError(reason))).toBe(reason);
  });
});
