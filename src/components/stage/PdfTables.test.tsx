import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { PdfInspection, PdfTablePreview } from "../../ipc.generated";
import { Stage } from "../../testing/stagePanels";
import { captionItems } from "../../testing/stagePreview";
import type { Lang } from "../../i18n";
import { PdfTables } from "./PdfTables";

afterEach(cleanup);

const table = (index: number, over: Partial<PdfTablePreview> = {}): PdfTablePreview => ({
  name: `Table ${index}`,
  page: index + 1,
  rows: 2,
  columns: 3,
  confidence: "high",
  firstRows: [
    [`a${index}`, "b", "c"],
    ["1", "2", "3"],
  ],
  ...over,
});
const pdf = (pdfTables: PdfTablePreview[] | undefined, tables = pdfTables?.length ?? 0): PdfInspection => ({
  pages: 9,
  positionedText: 0,
  tables,
  images: 0,
  imageFallbackPages: 0,
  textPreview: "",
  diagnostics: [],
  ...(pdfTables ? { pdfTables } : {}),
});
const show = (info: PdfInspection, lang: Lang = "en") =>
  render(
    <Stage lang={lang}>
      <PdfTables pdf={info} name="report.pdf" />
    </Stage>,
  );
const rules = () => [...document.querySelectorAll(".pdftables__rule")].map((rule) => [...rule.children].map((part) => part.textContent));
const bodies = () =>
  [...document.querySelectorAll(".pdftables__table")].map((section) =>
    [...section.querySelectorAll("tbody tr")].map((row) => [...row.querySelectorAll("td")].map((cell) => cell.textContent)),
  );

describe("the tables found in a PDF", () => {
  it("lists five tables in the engine's order, each under its name, page, rows and columns", () => {
    show(pdf([0, 1, 2, 3, 4].map((index) => table(index, index === 0 ? { rows: 1, columns: 1, firstRows: [["a0"]] } : {}))));
    expect(rules()).toEqual([
      ["Table 0", "Page 1", "1 row", "1 column"],
      ["Table 1", "Page 2", "2 rows", "3 columns"],
      ["Table 2", "Page 3", "2 rows", "3 columns"],
      ["Table 3", "Page 4", "2 rows", "3 columns"],
      ["Table 4", "Page 5", "2 rows", "3 columns"],
    ]);
    expect(bodies().map((rows) => rows[0][0])).toEqual(["a0", "a1", "a2", "a3", "a4"]);
    expect(bodies()[1]).toEqual([
      ["a1", "b", "c"],
      ["1", "2", "3"],
    ]);
    expect(captionItems()).toEqual(["Tables found from the layout of each page"]);
  });

  it("marks only a low-confidence table, in words", () => {
    show(pdf([table(0), table(1, { confidence: "low" }), table(2, { confidence: "medium" })]));
    expect(rules().map((rule) => rule.at(-1))).toEqual(["3 columns", "Low confidence", "3 columns"]);
    expect(document.querySelectorAll(".kv__mark")).toHaveLength(1);
  });

  it("names each table by its own heading, a low-confidence and an Arabic one alike", () => {
    show(pdf([table(0, { confidence: "low" }), table(1, { name: "جدول المبيعات" })]));
    const headings = screen.getAllByRole("heading", { level: 3 });
    const tables = screen.getAllByRole("table");
    expect(new Set(headings.map((heading) => heading.id)).size).toBe(2);
    expect(tables.map((grid) => document.getElementById(grid.getAttribute("aria-labelledby")!))).toEqual(headings);
    expect(screen.getByRole("table", { name: /Table 0.*Low confidence/ })).toBe(tables[0]);
    expect(screen.getByRole("table", { name: /جدول المبيعات/ })).toBe(tables[1]);
  });

  it("leaves the first item of a heading in the page's direction, whatever the table's name is written in", () => {
    show(pdf([table(0, { name: "Sales 2026" })]), "ar");
    const [first] = document.querySelector(".pdftables__rule")!.children;
    expect(first.hasAttribute("dir")).toBe(false);
    expect(first.querySelector("[dir=auto]")!.textContent).toBe("Sales 2026");
  });

  it("says how many of the tables are listed when the engine lists fewer than it found", () => {
    show(pdf(Array.from({ length: 32 }, (_, index) => table(index)), 40));
    expect(document.querySelectorAll(".pdftables__table")).toHaveLength(32);
    expect(captionItems()).toEqual(["Tables found from the layout of each page", "First 32 of 40 tables"]);
  });

  it("says the rows are the first ones when a table holds more than are shown", () => {
    show(pdf([table(0, { rows: 500 })]));
    expect(captionItems()).toEqual(["Tables found from the layout of each page", "first 2 rows of each"]);
  });

  it("states that no table was found and draws no grid", () => {
    show(pdf(undefined));
    expect(screen.getByText("No tables were found in this PDF")).toBeTruthy();
    expect(document.querySelector("table")).toBeNull();
    expect(document.querySelector(".pdftables__table")).toBeNull();
    cleanup();
    show(pdf([]));
    expect(document.querySelector("table")).toBeNull();
  });

  it("is one named region the keyboard can reach and scroll", () => {
    show(pdf([table(0)]));
    const region = screen.getByRole("region", { name: "Tables of report.pdf" });
    expect(region.tabIndex).toBe(0);
  });

  it("is worded in Arabic", () => {
    show(pdf([table(0, { confidence: "low" })]), "ar");
    expect(document.querySelector(".kv__mark")!.textContent).not.toBe("Low confidence");
    expect(document.body.textContent).not.toMatch(/Low confidence|Tables found/);
  });
});
