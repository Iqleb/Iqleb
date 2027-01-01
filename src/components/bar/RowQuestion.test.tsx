import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import type { RowQuestion } from "../../hooks/useRowQuestion";
import { CODES } from "../../testing/locales";
import { PHASES, Stage, filePanel } from "../../testing/stagePanels";
import { makeTranslator, type Lang } from "../../i18n";

const ASKED: RowQuestion = { status: "asked", rows: 2_500_000, atLeast: false, sheets: 3 };
const answers = { onContinue: vi.fn(), onColumn: vi.fn(), onCancel: vi.fn() };
const setTarget = vi.fn();

const show = (rowQuestion: RowQuestion, lang: Lang = "en") =>
  render(<Stage lang={lang}>{filePanel(PHASES.ready, {}, { target: "xlsx", setTarget, rowQuestion, rowAnswers: answers })}</Stage>);
const names = () => [...document.querySelectorAll(".bar button")].map((button) => button.textContent);

beforeEach(() => vi.clearAllMocks());
afterEach(cleanup);

describe("the question before a table that is too long for one sheet", () => {
  it("gives the facts and three ways on, each a button", () => {
    show(ASKED);
    const said = screen.getByRole("alert").textContent;
    for (const fact of ["Too many rows for Excel", "2,500,000 rows", "A sheet holds 1,048,575 rows", "Fits on 3 sheets"]) expect(said).toContain(fact);
    expect(names()).toEqual(["Cancel", "Choose another format", "Split by a column", "Continue on more sheets"]);
    expect(screen.queryByRole("button", { name: "Convert" })).toBeNull();
  });

  it("takes each answer from the keyboard", () => {
    show(ASKED);
    for (const [name, answer] of [
      ["Continue on more sheets", answers.onContinue],
      ["Split by a column", answers.onColumn],
      ["Cancel", answers.onCancel],
    ] as const) {
      const button = screen.getByRole("button", { name });
      expect(button.tabIndex).toBe(0);
      fireEvent.click(button, { detail: 0 });
      expect(answer).toHaveBeenCalledOnce();
    }
    expect(screen.getByRole("button", { name: "Cancel" }).dataset.action).toBe("cancel");
    expect(screen.getByRole("button", { name: "Continue on more sheets" }).dataset.focus).toBe("file");
  });

  it("offers every other format", () => {
    show(ASKED);
    fireEvent.click(screen.getByRole("button", { name: "Choose another format" }));
    expect(document.querySelector('[data-value="xlsx"]')).toBeNull();
    fireEvent.click(document.querySelector('[data-value="parquet"]')!);
    expect(setTarget).toHaveBeenCalledWith("parquet");
  });

  it("ignores the second half of the double click that opened it", () => {
    show(ASKED);
    fireEvent.click(screen.getByRole("button", { name: "Continue on more sheets" }), { detail: 2 });
    expect(answers.onContinue).not.toHaveBeenCalled();
  });

  it("offers no split when a workbook cannot hold it", () => {
    show({ status: "asked", rows: 209_715_000, atLeast: true, sheets: null });
    expect(screen.getByRole("alert").textContent).toContain("At least 209,715,000 rows");
    expect(names()).toEqual(["Cancel", "Choose another format"]);
  });

  it("shows the count with its progress and a way out", () => {
    show({ status: "counting", operationId: "a", rows: 12_000, percent: 40 });
    expect(screen.getByRole("progressbar", { name: "Counting rows" }).getAttribute("aria-valuenow")).toBe("40");
    expect(screen.getByText("Reading row 12,000")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }), { detail: 0 });
    expect(answers.onCancel).toHaveBeenCalledOnce();
  });

  it.each(CODES)("is complete in %s", (lang) => {
    show(ASKED, lang);
    const t = makeTranslator(lang);
    expect(screen.getByRole("button", { name: t("splitContinue") })).toBeTruthy();
    expect(document.querySelector(".bar")!.textContent).not.toMatch(/[{}|]/);
  });
});
