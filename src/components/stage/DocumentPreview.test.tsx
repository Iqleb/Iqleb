import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import { DocumentPreview } from "./DocumentPreview";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import type { PreviewBlock } from "../../ipc.generated";

afterEach(cleanup);

const t = makeTranslator("en");

function renderPreview(blocks: PreviewBlock[], text = "") {
  return render(
    <I18nContext.Provider value={t}>
      <DocumentPreview blocks={blocks} text={text} />
    </I18nContext.Provider>,
  );
}

describe("DocumentPreview", () => {
  it.each([
    ["wider than the text", 900, 0, "Table"],
    ["as wide as the text", 500, -1, null],
  ])("makes a table that is %s a Tab stop with a name only when it scrolls", (_, tableWidth, tabIndex, name) => {
    vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(tableWidth);
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(500);
    renderPreview([{ kind: "tableRow", level: null, page: null, text: "Quarter\tTotal" }]);
    vi.restoreAllMocks();
    const box = screen.getByRole("table").parentElement!;
    expect([box.tabIndex, box.getAttribute("aria-label"), box.getAttribute("role")]).toEqual([tabIndex, name, name && "group"]);
  });

  it("reads like the document: headings, paragraphs, lists, quotes, code and tables", () => {
    renderPreview([
      { kind: "heading", level: 1, page: null, text: "Quarterly report" },
      { kind: "heading", level: 2, page: null, text: "Summary" },
      { kind: "paragraph", level: null, page: null, text: "Sales rose." },
      { kind: "listItem", level: 1, page: null, text: "North" },
      { kind: "listItem", level: 2, page: null, text: "Oslo" },
      { kind: "quote", level: null, page: null, text: "Best quarter yet." },
      { kind: "code", level: null, page: null, text: "total = 12" },
      { kind: "tableRow", level: null, page: null, text: "Quarter\tTotal" },
      { kind: "tableRow", level: null, page: null, text: "Q1\t12" },
    ]);
    const region = screen.getByRole("region", { name: "Text preview" });
    expect(region.tabIndex).toBe(0);
    expect(within(region).getByRole("heading", { level: 3, name: "Quarterly report" })).toBeTruthy();
    expect(within(region).getByRole("heading", { level: 4, name: "Summary" })).toBeTruthy();
    expect(within(region).getByText("Sales rose.").tagName).toBe("P");
    expect(within(region).getAllByRole("listitem").map((item) => item.dataset.level)).toEqual(["1", "2"]);
    expect(region.querySelector("blockquote")?.textContent).toBe("Best quarter yet.");
    expect(region.querySelector("pre code")?.textContent).toBe("total = 12");
    const rows = within(region).getAllByRole("row").map((row) => within(row).getAllByRole("cell").map((cell) => cell.textContent));
    expect(rows).toEqual([["Quarter", "Total"], ["Q1", "12"]]);
    expect(document.querySelector("dl")).toBeNull();
  });

  it("labels the pages of a PDF and names runs of scanned pages", () => {
    renderPreview([
      { kind: "paragraph", level: null, page: 1, text: "Cover" },
      { kind: "imagePage", level: null, page: 2, text: "" },
      { kind: "imagePage", level: null, page: 3, text: "" },
      { kind: "paragraph", level: null, page: 4, text: "Totals" },
      { kind: "imagePage", level: null, page: 5, text: "" },
    ]);
    expect([...document.querySelectorAll(".reading__page")].map((label) => label.textContent)).toEqual(["Page 1", "Page 4"]);
    expect([...document.querySelectorAll(".reading__scanned")].map((line) => line.textContent)).toEqual([
      "Pages 2–3 are scanned images",
      "Page 5 is a scanned image",
    ]);
  });

  it("falls back to the plain text when there are no blocks", () => {
    renderPreview([], "Heading\nBody");
    expect(screen.getByRole("region", { name: "Text preview" }).textContent).toBe("Heading\nBody");
  });

  it("renders nothing when there is neither text nor blocks", () => {
    const { container } = renderPreview([], "");
    expect(container.innerHTML).toBe("");
  });
});
