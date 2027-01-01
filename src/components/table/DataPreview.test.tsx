import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import type { Inspection } from "../../ipc.generated";
import { DataPreview } from "./DataPreview";
import { inspection } from "../../testing/inspection";

const t = makeTranslator("en");
const STATS = { nullCount: 1, min: "1", max: "9", distinct: 9, distinctExact: true };

function info(over: Partial<Inspection> = {}): Inspection {
  return inspection({
    columns: [
      { name: "id", type: "integer", stats: STATS },
      { name: "city", type: "string", stats: STATS },
      { name: "paid", type: "boolean", stats: STATS },
      { name: "blob", type: "binary", stats: STATS },
    ],
    sample: Array.from({ length: 10 }, (_, i) => [String(i + 1), i === 1 ? "" : "Oslo", i === 2 ? null : "false", "AP9h"]),
    statsScope: { source: "scan", rows: 10, complete: false },
    ...over,
  });
}

function renderPreview(value: Inspection, lang: "en" | "ar" = "en") {
  return render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <DataPreview info={value} />
    </I18nContext.Provider>,
  );
}

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  document.documentElement.removeAttribute("dir");
});

describe("DataPreview", () => {
  it("shows all ten sampled rows in a named, focusable region with row numbers", () => {
    renderPreview(info());
    const region = screen.getByRole("region", { name: t("previewLabel") });
    expect(region.getAttribute("tabindex")).toBe("0");
    const rows = within(region).getAllByRole("row");
    expect(rows).toHaveLength(11);
    expect(within(rows[10]).getByRole("rowheader").textContent).toBe("10");
    expect(screen.getByText(t("previewFirstRows", { count: 10 }))).toBeTruthy();
  });

  it("names each column with its type for screen readers and draws the type as an icon", () => {
    const { container } = renderPreview(info());
    const headers = screen.getAllByRole("columnheader");
    expect(headers[0].textContent).toBe(t("rowNumber"));
    expect(headers[1].querySelector(".data__col")?.textContent).toBe(`id, ${t("columnTypeInteger")}`);
    expect(headers[2].querySelector(".data__col")?.textContent).toBe(`city, ${t("columnTypeString")}`);
    expect(headers[1].querySelector(".icon--integer")?.getAttribute("aria-hidden")).toBe("true");
    expect(headers[2].querySelector(".icon--text")).not.toBeNull();
    expect(container.querySelector(".colstats, .badge")).toBeNull();
    expect(container.textContent).not.toContain("distinct");
  });

  it("marks null, empty text and false without relying on colour alone", () => {
    const { container } = renderPreview(info());
    const cells = container.querySelectorAll("tbody tr");
    const nullCell = cells[2].querySelectorAll("td")[2];
    expect(nullCell.querySelector(".data__null")?.textContent).toBe(`null${t("nullValue")}`);
    expect(cells[1].querySelectorAll("td")[1].textContent).toBe(t("emptyText"));
    expect(cells[0].querySelectorAll("td")[2].hasAttribute("data-false")).toBe(true);
    expect(cells[0].querySelectorAll("td")[0].getAttribute("data-type")).toBe("integer");
    expect(cells[0].querySelectorAll("td")[1].querySelector(".data__value")?.getAttribute("dir")).toBe("auto");
  });

  it("says when every row is shown and when there are none", () => {
    renderPreview(info({ rowCount: 3, sample: [["1", "a", "true", "x"], ["2", "b", "true", "x"], ["3", "c", "true", "x"]] }));
    expect(screen.getByText(t("previewAllRows", { count: 3 }))).toBeTruthy();
    cleanup();
    renderPreview(info({ rowCount: 0, sample: [] }));
    expect(screen.getByText("This file has 4 columns and no rows.")).toBeTruthy();
    expect(screen.getAllByRole("columnheader")).toHaveLength(5);
  });

  it("is one tab stop across the header and moves with the arrow, Home and End keys", () => {
    renderPreview(info());
    const cols = [...document.querySelectorAll<HTMLElement>(".data__col")];
    expect(cols.map((col) => col.tabIndex)).toEqual([0, -1, -1, -1]);
    cols[0].focus();
    fireEvent.keyDown(cols[0], { key: "ArrowRight" });
    expect(document.activeElement).toBe(cols[1]);
    expect(cols.map((col) => col.tabIndex)).toEqual([-1, 0, -1, -1]);
    fireEvent.keyDown(cols[1], { key: "End" });
    expect(document.activeElement).toBe(cols[3]);
    fireEvent.keyDown(cols[3], { key: "ArrowRight" });
    expect(document.activeElement).toBe(cols[3]);
    fireEvent.keyDown(cols[3], { key: "Home" });
    expect(document.activeElement).toBe(cols[0]);
  });

  it("shows the whole header it moves to", () => {
    const scrolled = vi.fn();
    Element.prototype.scrollIntoView = function into(this: Element, options?: boolean | ScrollIntoViewOptions) {
      scrolled(this.tagName, this.querySelector(".data__name")?.textContent, options);
    };
    renderPreview(info());
    const cols = [...document.querySelectorAll<HTMLElement>(".data__col")];
    cols[0].focus();
    fireEvent.keyDown(cols[0], { key: "End" });
    expect(scrolled.mock.calls).toEqual([["TH", cols[3].querySelector(".data__name")!.textContent, { block: "nearest", inline: "nearest" }]]);
    Reflect.deleteProperty(Element.prototype, "scrollIntoView");
  });

  it("retains a header tab stop when columns shrink", () => {
    const value = info();
    const { container, rerender } = renderPreview(value);
    const first = container.querySelector<HTMLElement>(".data__col")!;
    act(() => first.focus());
    fireEvent.keyDown(first, { key: "End" });
    expect([...container.querySelectorAll<HTMLElement>(".data__col")].map((c) => c.tabIndex)).toEqual([-1, -1, -1, 0]);
    rerender(
      <I18nContext.Provider value={makeTranslator("en")}>
        <DataPreview info={{ ...value, columns: [value.columns[0]], sample: [["1"]] }} />
      </I18nContext.Provider>,
    );
    expect([...container.querySelectorAll<HTMLElement>(".data__col")].map((c) => c.tabIndex)).toEqual([0]);
  });

  it("creates no header tab stop for an empty column list", () => {
    renderPreview(info({ columns: [], sample: [] }));
    expect(document.querySelectorAll(".data__col")).toHaveLength(0);
  });

  it("mirrors the arrow keys in a right-to-left layout", () => {
    document.documentElement.setAttribute("dir", "rtl");
    renderPreview(info(), "ar");
    const cols = [...document.querySelectorAll<HTMLElement>(".data__col")];
    cols[0].focus();
    fireEvent.keyDown(cols[0], { key: "ArrowLeft" });
    expect(document.activeElement).toBe(cols[1]);
    fireEvent.keyDown(cols[1], { key: "ArrowRight" });
    expect(document.activeElement).toBe(cols[0]);
  });
});
