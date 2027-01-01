import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { errorBody, makeTranslator } from "../../i18n";
import type { AppError, DesktopInspection } from "../../ipc.generated";
import { NO_DIALECT, type Phase } from "../../state";
import { ExcelRefusalFace, excelRefusal } from "./ExcelRefusal";
import { CODES } from "../../testing/locales";
import { filePanel } from "../../testing/stagePanels";
import { inspection } from "../../testing/inspection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

const t = makeTranslator("en");
const error = (kind: AppError["kind"], fields: Record<string, string>): AppError => ({ kind, message: "raw engine text", fields });
const DATE = error("excel-date-out-of-range", { path: "/d/people.csv", column: "born", value: "1899-12-30" });
const ROWS = error("excel-row-limit", { rows: "1048576", atLeast: "true" });
const CELL = error("excel-cell-length", { path: "/d/people.csv", column: "notes", row: "12", length: "40000", line: "14" });
const COLUMNS = error("excel-column-limit", { columns: "20000" });
const TARGETS = [
  { value: "parquet", label: "Parquet" },
  { value: "jsonl", label: "JSON Lines" },
];

afterEach(cleanup);

describe("Excel refusal facts", () => {
  it("names the column and the date Excel can't hold, and marks both", () => {
    expect(excelRefusal(DATE, t)).toEqual({
      fact: "Column “born” holds 1899-12-30",
      limit: "Excel dates start at 1900-01-01",
      chooseTitle: "Parquet and JSONL keep dates before 1900",
      mark: { column: "born", value: "1899-12-30", line: "Excel dates start at 1900-01-01, so 1899-12-30 can’t be one" },
      fixedByText: true,
    });
  });

  it("names the other end of the range for a year past 9999", () => {
    const late = excelRefusal(error("excel-date-out-of-range", { column: "due", value: "+10000-01-01" }), t)!;
    expect(late.limit).toBe("Excel dates end at 9999-12-31");
    expect(late.mark!.line).toBe("Excel dates end at 9999-12-31, so +10000-01-01 can’t be one");
  });

  it("shows a time of day alone as the time, not as the day the engine pads it with", () => {
    const time = excelRefusal(error("excel-date-out-of-range", { column: "at", value: "1899-12-31T09:30:00" }), t)!;
    expect(time.fact).toBe("Column “at” holds 09:30:00");
    expect(time.limit).toBe("Excel can’t hold a time of day alone");
    expect(time.mark).toEqual({ column: "at", value: "09:30:00", line: "Excel can’t hold a time of day alone" });
    expect(time.fixedByText).toBe(true);
  });

  it("counts the rows against a sheet, exactly or as at least", () => {
    expect(excelRefusal(ROWS, t)).toEqual({
      fact: "At least 1,048,576 rows",
      limit: "A sheet holds 1,048,575 rows under its header row",
      chooseTitle: "Parquet and CSV have no row limit",
      mark: null,
      fixedByText: false,
    });
    expect(excelRefusal(error("excel-row-limit", { rows: "2000000", atLeast: "false" }), t)!.fact).toBe("2,000,000 rows");
  });

  it("names the column and the line of a cell that is too long, and marks the column", () => {
    expect(excelRefusal(CELL, t)).toEqual({
      fact: "Column “notes” holds 40,000 characters on line 14",
      limit: "An Excel cell holds 32,767 characters",
      mark: { column: "notes", line: "An Excel cell holds 32,767 characters" },
      fixedByText: false,
    });
    const noLine = excelRefusal(error("excel-cell-length", { column: "notes", row: "12", length: "40000" }), t)!;
    expect(noLine.fact).toBe("Column “notes” holds 40,000 characters in row 12");
  });

  it.each([
    ["ar", "في السطر 14"],
    ["es", "en la línea 14"],
    ["fr", "à la ligne 14"],
  ] as const)("calls the place of a cell in a text file a line, not a row, in %s", (lang, place) => {
    expect(excelRefusal(CELL, makeTranslator(lang))!.fact.endsWith(place)).toBe(true);
  });

  it("counts characters in Arabic with words that fit every number", () => {
    const ar = makeTranslator("ar");
    for (const length of ["32768", "33001", "33003", "40000"]) {
      const cell = { path: "/d/people.csv", column: "notes", row: "12", length };
      for (const fields of [cell, { ...cell, line: "14" }, { ...cell, row: "0", position: "3" }]) {
        const refused = error("excel-cell-length", fields);
        for (const text of [excelRefusal(refused, ar)!.fact, errorBody(ar, refused)]) expect(text).toMatch(/\d من الأحرف/);
      }
    }
  });

  it("names a column name that is too long, and marks nothing", () => {
    const header = excelRefusal(error("excel-cell-length", { column: "x", row: "0", length: "33000" }), t)!;
    expect(header.fact).toBe("A column name holds 33,000 characters");
    expect(header.mark).toBeNull();
  });

  it("counts the columns against a sheet", () => {
    expect(excelRefusal(COLUMNS, t)).toEqual({
      fact: "20,000 columns",
      limit: "An Excel sheet holds 16,384 columns",
      mark: null,
      fixedByText: false,
    });
  });

  it("offers read-as-text only for the refusal it fixes", () => {
    const fixed = [DATE, ROWS, CELL, COLUMNS].map((refused) => excelRefusal(refused, t)!.fixedByText);
    expect(fixed).toEqual([true, false, false, false]);
  });

  it("leaves every other failure to the ordinary failed face", () => {
    expect(excelRefusal(error("read-failed", {}), t)).toBeNull();
  });

  it.each(CODES)("never shows the engine's own text in %s", (lang) => {
    const tr = makeTranslator(lang);
    for (const refused of [DATE, ROWS, CELL, COLUMNS]) {
      const { fact, limit } = excelRefusal(refused, tr)!;
      expect(`${fact} ${limit}`).not.toContain("raw engine text");
      expect(fact).not.toBe("");
      expect(limit).not.toBe("");
    }
  });
});

describe("Excel refusal face", () => {
  function show(refused: AppError, onReadAsText?: () => void) {
    const onChoose = vi.fn();
    render(
      <ExcelRefusalFace
        refusal={excelRefusal(refused, t)!}
        name="people.csv"
        target="xlsx"
        targets={TARGETS}
        onChoose={onChoose}
        onReadAsText={onReadAsText}
      />,
    );
    return onChoose;
  }

  it("says which format it couldn't convert to, the fact and the limit, and that no new file was saved", () => {
    show(DATE);
    const bar = document.querySelector(".bar")!;
    expect(bar.getAttribute("data-face")).toBe("failed");
    const alert = within(bar as HTMLElement).getByRole("alert");
    expect(alert.querySelector("strong")!.textContent).toBe("Couldn’t convert to XLSX");
    expect(alert.contains(document.getElementById("error-text"))).toBe(true);
    expect(alert.textContent).toContain("Excel dates start at 1900-01-01");
    expect(within(bar as HTMLElement).queryByRole("status")).toBeNull();
    expect([...document.querySelectorAll("#error-text > span")].map((part) => part.textContent)).toEqual([
      "Column “born” holds 1899-12-30",
      "Excel dates start at 1900-01-01",
    ]);
    expect(bar.textContent).toContain(t("nothingWritten"));
    expect(bar.querySelector(".icon--circle-x")!.getAttribute("aria-hidden")).toBe("true");
  });

  it("keeps each date of the fact and the limit in one piece, which a line would else break at its hyphens", () => {
    show(DATE);
    expect([...document.querySelectorAll("#error-text > span > span")].map((date) => date.textContent)).toEqual(["1899-12-30", "1900-01-01"]);
  });

  it("always offers another format, and hands the choice on", () => {
    for (const refused of [DATE, ROWS, CELL, COLUMNS]) {
      const onChoose = show(refused);
      const choose = screen.getByRole("button", { name: "Choose another format" });
      expect(choose.textContent).toBe("Choose another format");
      expect(choose.getAttribute("aria-haspopup")).toBe("listbox");
      fireEvent.click(choose);
      const options = within(screen.getByRole("listbox", { name: "Choose another format" })).getAllByRole("option");
      expect(options.map((option) => option.textContent)).toEqual(["Parquet", "JSON Lines"]);
      expect(options.every((option) => option.getAttribute("aria-selected") === "false")).toBe(true);
      fireEvent.click(options[1]);
      expect(onChoose).toHaveBeenCalledWith("jsonl");
      cleanup();
    }
  });

  it("offers read-as-text only when given the action, and says what it does", () => {
    show(ROWS);
    expect(document.querySelector("[data-read-as-text]")).toBeNull();
    cleanup();
    const onReadAsText = vi.fn();
    show(DATE, onReadAsText);
    const button = screen.getByRole("button", { name: "Read every column as text" });
    expect(button.getAttribute("aria-description")).toBe(
      "Reads people.csv again with every column as text, so each value is kept exactly as written",
    );
    expect(button.getAttribute("data-focus")).toBe("file");
    fireEvent.click(button);
    expect(onReadAsText).toHaveBeenCalledTimes(1);
  });

  it("has no dead control: every button acts", () => {
    show(DATE, vi.fn());
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Read every column as text",
      "Choose another format",
    ]);
    expect(document.querySelector("button[disabled], [aria-disabled=true]")).toBeNull();
  });
});

describe("Excel refusal in the file panel", () => {
  const info = inspection({
    columns: [
      { name: "id", type: "integer", arrowType: "Int64" },
      { name: "born", type: "date", arrowType: "Date32" },
    ] as DesktopInspection["columns"],
    rowCount: 2,
    sample: [
      ["1", "1985-03-02"],
      ["2", "1899-12-30"],
    ],
    fileBytes: 2048,
  });

  function panel(refused: AppError | null, over: { allStrings?: boolean; format?: string } = {}) {
    const calls = { setTarget: vi.fn(), onDismissError: vi.fn(), onConvertAsText: vi.fn(), applyDialect: vi.fn() };
    const shown = { ...info, format: over.format ?? "csv" } as DesktopInspection;
    const phase: Extract<Phase, { name: "ready" }> = { name: "ready", path: "/d/people.csv", info: shown, sheet: null, lastOutcome: refused ? "failed" : undefined };
    render(
      <I18nContext.Provider value={t}>
        {filePanel(phase, {}, {
          target: "xlsx",
          setTarget: calls.setTarget,
          dialect: { ...NO_DIALECT, allStrings: over.allStrings ?? false },
          applyDialect: calls.applyDialect,
          columnTypesDefault: "byTarget",
          columnTypesTouched: false,
          onConvertAsText: calls.onConvertAsText,
          error: refused,
          onDismissError: calls.onDismissError,
        })}
      </I18nContext.Provider>,
    );
    return calls;
  }

  it("marks the column and the value in the table, and names the stage as failed", () => {
    panel(DATE);
    expect(document.querySelector("section.filestage")!.getAttribute("aria-label")).toBe("Conversion of people.csv, failed");
    expect(document.querySelector("[data-mark=refused]")!.closest("th")!.textContent).toContain("born");
    expect([...document.querySelectorAll("td[data-bad]")].map((cell) => cell.textContent)).toEqual([
      "1899-12-30, a date Excel can’t hold",
    ]);
    expect(document.querySelector("[data-line=refused]")!.textContent).toBe("Excel dates start at 1900-01-01, so 1899-12-30 can’t be one");
  });

  it("runs the conversion again as text from the bar, and keeps the box in the caption", () => {
    const calls = panel(DATE);
    fireEvent.click(document.querySelector<HTMLElement>("[data-read-as-text]")!);
    expect(calls.onConvertAsText).toHaveBeenCalledTimes(1);
    fireEvent.click(within(document.querySelector<HTMLElement>(".data__caption")!).getByRole("checkbox"));
    expect(calls.applyDialect).toHaveBeenCalledWith({ ...NO_DIALECT, allStrings: true });
  });

  it("does not offer read-as-text when the file is already read as text, or guesses no types", () => {
    panel(DATE, { allStrings: true });
    expect(document.querySelector("[data-read-as-text]")).toBeNull();
    cleanup();
    panel(DATE, { format: "parquet" });
    expect(document.querySelector("[data-read-as-text]")).toBeNull();
    expect(screen.getByRole("button", { name: "Choose another format" })).toBeTruthy();
  });

  it("clears the refusal when another format is chosen, and leaves the refused one out of the list", () => {
    const calls = panel(ROWS);
    fireEvent.click(screen.getByRole("button", { name: "Choose another format" }));
    const options = screen.getAllByRole("option");
    expect(options.map((option) => option.getAttribute("data-value"))).not.toContain("xlsx");
    fireEvent.click(options.find((option) => option.getAttribute("data-value") === "parquet")!);
    expect(calls.setTarget).toHaveBeenCalledWith("parquet");
    expect(calls.onDismissError).toHaveBeenCalledTimes(1);
  });

  it("keeps the ordinary failed face for any other failure", () => {
    panel(error("read-failed", {}));
    expect(screen.queryByRole("button", { name: "Choose another format" })).toBeNull();
    expect(document.querySelector("[data-mark=refused]")).toBeNull();
  });
});
