import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render } from "@testing-library/react";
import { Notices } from "./Notices";
import { I18nContext } from "../../hooks/useI18n";
import { LANGS, makeTranslator, type Lang } from "../../i18n";
import type { Message } from "../../messages";

afterEach(cleanup);

const names = (count: number) => Array.from({ length: count }, (_, i) => `column_${i + 1}`);

function rows(lang: Lang, message: Message): string[] {
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <Notices messages={[message]} />
    </I18nContext.Provider>,
  );
  return [...document.querySelectorAll(".notice__details li")].map((li) => li.textContent ?? "");
}

const columns = (details: string[]): Message => ({ id: "c", title: "Columns", details, detailsAreNames: true });

describe.each(LANGS.map(({ code }) => code))("notice Details in %s", (lang) => {
  const t = makeTranslator(lang);

  it("lists 12 names and no more line", () => {
    expect(rows(lang, columns(names(12)))).toEqual(names(12));
  });

  it("lists 12 of 13 names and one more line", () => {
    expect(rows(lang, columns(names(13)))).toEqual([...names(12), t("noticeDetailsMore", { count: 1 })]);
  });

  it("lists 12 of 5,000 names and the rest as one line", () => {
    const shown = rows(lang, columns(names(5000)));
    expect(shown).toHaveLength(13);
    expect(shown.at(-1)).toBe(t("noticeDetailsMore", { count: 4988 }));
    expect(shown.at(-1)).toMatch(/4[,.  ٬]?988/);
  });

  it("cuts a 100-character name to 40 characters and an ellipsis", () => {
    expect(rows(lang, columns(["n".repeat(100), "b"]))).toEqual([`${"n".repeat(40)}…`, "b"]);
  });

  it("gives the more line automatic direction", () => {
    rows(lang, columns(names(13)));
    expect(document.querySelector(".notice__details li:last-child > bdi")!.getAttribute("dir")).toBe("auto");
  });
});

describe("notice Details cut", () => {
  it("keeps a 40-character name whole", () => {
    expect(rows("en", columns(["n".repeat(40)]))).toEqual(["n".repeat(40)]);
  });

  it("cuts a 41-character name", () => {
    expect(rows("en", columns(["n".repeat(41)]))).toEqual([`${"n".repeat(40)}…`]);
  });

  it("never splits a surrogate pair or a combining sequence", () => {
    const astral = `${"n".repeat(39)}😀😀`;
    const combining = `${"n".repeat(39)}éé`;
    expect(rows("en", columns([astral, combining]))).toEqual([`${"n".repeat(39)}😀…`, `${"n".repeat(39)}é…`]);
  });

  it("leaves sentence details whole", () => {
    const sentence = `Page 2 · ${"a long engine sentence ".repeat(5)}`;
    expect(rows("en", { id: "d", title: "Pages", details: [...names(11), sentence] })).toEqual([...names(11), sentence]);
  });

  it("says and 1 more and and 4,988 more in English", () => {
    const t = makeTranslator("en");
    expect(t("noticeDetailsMore", { count: 1 })).toBe("and 1 more");
    expect(t("noticeDetailsMore", { count: 4988 })).toBe("and 4,988 more");
  });
});
