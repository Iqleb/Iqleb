import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import type { SplitPlanState } from "../../hooks/useSplitPlan";
import { makeTranslator, type Lang } from "../../i18n";
import type { AppError } from "../../ipc.generated";
import type { Split } from "../../split";
import { CODES } from "../../testing/locales";
import { LivePanel, openAllSettings, ready, settingRows } from "../../testing/settingsTab";

const NO_STATS = { nullCount: null, min: null, max: null, distinct: null, distinctExact: false };
const info = { rowCount: 2_500_000, columns: ["city", "year"].map((name) => ({ name, type: "string" as const, stats: NO_STATS })) };
const plan: SplitPlanState = {
  status: "ready",
  plan: {
    rows: 2_500_000,
    values: 2,
    sheetLimit: 200,
    tooManySheets: false,
    sheets: [
      { name: "Oslo", rows: 1_048_575, followOn: false },
      { name: "Oslo (2)", rows: 451_425, followOn: true },
      { name: "Rome", rows: 1_000_000, followOn: false },
    ],
  },
};
const tooMany: SplitPlanState = { status: "ready", plan: { rows: null, values: null, sheetLimit: 200, tooManySheets: true, sheets: [] } };
const refused = (detailTag: string, kind = "read-failed"): SplitPlanState => ({
  status: "refused",
  error: { kind, message: "raw", fields: { path: "/d/a.csv", detailTag, column: "city", available: "'year'", detail: "raw" } } as AppError,
});

function show(split: Split | null, splitPlan: SplitPlanState | null = null, lang: Lang = "en", target = "xlsx") {
  return render(<LivePanel phase={ready(info)} target={target} start={{ split }} over={{ splitPlan }} lang={lang} />);
}

const field = () => screen.getByRole<HTMLSelectElement>("combobox", { name: "Split into sheets" });
const convert = () => screen.getByRole("button", { name: "Convert" });

afterEach(cleanup);

describe("splitting a table into sheets", () => {
  it("is offered under All with the header names, and drawn on the stage once chosen", () => {
    show(null);
    expect(screen.queryByRole("combobox", { name: "Split into sheets" })).toBeNull();
    openAllSettings();
    const row = settingRows().find((each) => each.dataset.setting === "split")!;
    const select = within(row).getByRole<HTMLSelectElement>("combobox");
    expect([...select.options].map((option) => option.text)).toEqual(["One sheet", "New sheet when one is full", "city", "year"]);
    fireEvent.change(select, { target: { value: "column:city" } });
    expect(document.querySelector<HTMLSelectElement>(".splitplan select")!.value).toBe("column:city");
  });

  it.each(["csv", "parquet"])("is not offered for %s", (target) => {
    show({ by: "rows" }, null, "en", target);
    openAllSettings();
    expect(settingRows().some((each) => each.dataset.setting === "split")).toBe(false);
    expect(document.querySelector(".splitplan")).toBeNull();
  });

  it("lists the sheets with their rows, reachable with the keyboard", () => {
    show({ by: "column", column: "city" }, plan);
    expect(screen.getByText("3 sheets · 2,500,000 rows")).toBeTruthy();
    const list = screen.getByRole("region", { name: "Sheets of the new workbook" });
    expect(list.tabIndex).toBe(0);
    expect(within(list).getAllByRole("row").slice(1).map((row) => row.textContent)).toEqual(["1Oslo1,048,575", "2Oslo (2) continued451,425", "3Rome1,000,000"]);
    expect(convert().getAttribute("aria-disabled")).toBeNull();
  });

  it("says how far the count is and leaves Convert free", () => {
    show({ by: "rows" }, { status: "counting", operationId: "a", rows: 12_000, percent: 4 });
    expect(screen.getByText("Reading row 12,000")).toBeTruthy();
    expect(convert().getAttribute("aria-disabled")).toBeNull();
  });

  it("waits for a column with the focus on the select", () => {
    show({ by: "column", column: null });
    expect(document.activeElement).toBe(field());
    expect(field().selectedOptions[0].text).toBe("Choose a column");
    expect(convert().getAttribute("aria-description")).toBe("Choose a column");
    fireEvent.change(field(), { target: { value: "column:year" } });
    expect(field().value).toBe("column:year");
    expect(convert().getAttribute("aria-disabled")).toBeNull();
  });

  it.each([
    ["too many sheets", tooMany, /needs more than 200 sheets/],
    ["a column that is gone", refused("split-column-not-found"), /no column 'city'/],
  ])("refuses %s beside the select and holds Convert", (_, state, words) => {
    show({ by: "column", column: "city" }, state);
    const said = screen.getByRole("alert");
    expect(said.textContent).toMatch(words);
    expect(field().getAttribute("aria-describedby")).toBe(said.id);
    expect(field().getAttribute("aria-invalid")).toBe("true");
    expect(convert().getAttribute("aria-disabled")).toBe("true");
    expect(convert().getAttribute("aria-description")).toMatch(words);
  });

  it("tells any other refusal and lets the conversion decide", () => {
    show({ by: "rows" }, refused("", "io"));
    expect(screen.getByRole("alert")).toBeTruthy();
    expect(convert().getAttribute("aria-disabled")).toBeNull();
  });

  it("moves the focus to Convert when the table goes back to one sheet", () => {
    show({ by: "rows" }, plan);
    field().focus();
    fireEvent.change(field(), { target: { value: "" } });
    expect(document.querySelector(".splitplan")).toBeNull();
    expect(document.activeElement).toBe(convert());
  });

  it("speaks of no column when full sheets alone are too many", () => {
    show({ by: "rows" }, tooMany);
    expect(screen.getByRole("alert").textContent).toMatch(/more than 200 sheets/);
    expect(screen.getByRole("alert").textContent).not.toMatch(/column/);
  });

  it("warns about the row limit only without a split", () => {
    show(null);
    expect(convert().getAttribute("aria-describedby")).not.toBeNull();
    cleanup();
    show({ by: "rows" }, plan);
    expect(convert().getAttribute("aria-describedby")).toBeNull();
  });

  it.each(CODES)("is complete in %s", (lang) => {
    show({ by: "column", column: "city" }, plan, lang);
    const t = makeTranslator(lang);
    expect(screen.getByRole("combobox", { name: t("splitSheets") })).toBeTruthy();
    expect(document.querySelector(".splitplan")!.textContent).not.toMatch(/[{}|]/);
  });
});
