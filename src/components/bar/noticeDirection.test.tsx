import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import { diagnosticDetail, type Message } from "../../messages";
import type { Diagnostic } from "../../ipc.generated";
import { ChangedLine } from "./ChangedLine";
import { NoticeList } from "./NoticeList";
import { Notices } from "./Notices";

afterEach(cleanup);

const t = makeTranslator("ar");
const diagnostic = (reason?: Diagnostic["reason"], page: number | null = null): Diagnostic => ({
  code: "unsupported-content",
  severity: "warning",
  location: { packagePart: null, page, slide: null, object: null },
  construct: "table",
  action: "omitted",
  fidelityImpact: "minor",
  message: "Borders dropped.",
  reason,
});
const element = diagnosticDetail(diagnostic({ id: "docx-element-unsupported", params: { element: "w:object" } }), t);
const property = diagnosticDetail(diagnostic({ id: "pdf-document-property-undecodable", params: { property: "Title" } }), t);
const onPage = diagnosticDetail(diagnostic({ id: "docx-element-unsupported", params: { element: "w:object" } }, 2), t);
const english = diagnosticDetail(diagnostic(), t);
const latinName = "\u2068order_id\u2069";
const cutLatinName = `\u2068${"n".repeat(60)}\u2069`;
const latinAfterDigit = "\u2068a\u2069 ٣ rows";
const arabicAfterNames = "\u2068a\u2069, \u2068b\u2069 عمودان";
const twoNames = "\u2068orders\u2069, \u2068الطلبات\u2069";

const SITES = {
  "a body in the notices list": (text: string) => [<NoticeList notices={[{ id: "a", title: "T", body: text }]} act={() => {}} />, ".npop__list > li > div > span"],
  "a detail in the notices list": (text: string) => [<NoticeList notices={[{ id: "a", title: "T", details: [text] }]} act={() => {}} />, ".npop__list ul > li > bdi"],
  "a line under Details": (text: string) => [<Notices messages={[{ id: "a", title: "T", details: [text] }]} />, ".notice__details li > bdi"],
  "the changed line": (text: string) => [<ChangedLine changed={[{ id: "a", title: "T", body: text }]} />, ".nline__detail"],
} as const;

const show = (ui: React.ReactNode) => render(<I18nContext.Provider value={t}>{ui}</I18nContext.Provider>);
const directions = (selector: string) => [...document.querySelectorAll(selector)].map((el) => el.getAttribute("dir"));

describe.each(Object.entries(SITES))("%s in Arabic", (_, site) => {
  it.each([element, property, arabicAfterNames])("is right to left when it starts with an isolated Latin name: %s", (text) => {
    const [ui, selector] = site(text);
    show(ui);
    expect(directions(selector as string)).toEqual(["rtl"]);
  });

  it.each([english, onPage, latinName, twoNames, latinAfterDigit])("keeps the direction of its first letter otherwise: %s", (text) => {
    const [ui, selector] = site(text);
    show(ui);
    expect(directions(selector as string)).toEqual(["auto"]);
  });
});

describe("notices of both kinds in one list", () => {
  const mixed: Message = { id: "a", title: "T", body: english, details: [element, english, property] };

  it("gives each sentence its own direction", () => {
    show(<NoticeList notices={[mixed, { id: "b", title: "T", body: element }]} act={() => {}} />);
    expect(directions(".npop__list > li > div > span")).toEqual(["auto", "rtl"]);
    expect(directions(".npop__list ul > li > bdi")).toEqual(["rtl", "auto", "rtl"]);
  });

  it("starts a list of names at the page's start side and isolates each name", () => {
    show(<NoticeList notices={[{ id: "a", title: "T", details: ["sales.csv", "مبيعات.csv"], detailsAreNames: true }]} act={() => {}} />);
    expect(directions(".npop__list ul > li")).toEqual([null, null]);
    expect([...document.querySelectorAll(".npop__list ul > li > bdi")].map((name) => name.textContent)).toEqual(["sales.csv", "مبيعات.csv"]);
  });

  it("keeps a cut Latin name left to right", () => {
    show(<Notices messages={[{ id: "a", title: "T", details: [cutLatinName], detailsAreNames: true }]} />);
    expect(directions(".notice__details li > bdi")).toEqual(["auto"]);
  });

  it("keeps every bullet on the side of the window's language", () => {
    show(<NoticeList notices={[mixed]} act={() => {}} />);
    show(<Notices messages={[mixed]} />);
    expect(directions(".npop__list ul > li, .notice__details li")).toEqual(Array(6).fill(null));
  });
});
