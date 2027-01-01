import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import type { DesktopInspection, Inspection, UiType } from "../../ipc.generated";
import { DataPreview } from "./DataPreview";
import { sourceLines, targetLines } from "./targetLine";
import { CODES } from "../../testing/locales";
import { inspection } from "../../testing/inspection";

const t = makeTranslator("en");
const text = (type: UiType, arrowType: string | undefined, target: string, allText = false) =>
  targetLines(type, arrowType, target, allText, t).map((line) => `${line.text}${line.code ?? ""}${line.after ?? ""}`);

afterEach(cleanup);

function info(format: string, columns: Inspection["columns"], sample: Inspection["sample"]): Inspection {
  return inspection({ format: format as DesktopInspection["format"], columns, sample, statsScope: { source: "scan", rows: sample.length, complete: false } });
}

function cardLines(value: Inspection, target: string, lang: Lang = "en", allText = false) {
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <DataPreview
        info={value}
        target={target}
        path="/d/orders.csv"
        columnTypes={{ allText, touched: false, setting: "byTarget" }}
      />
    </I18nContext.Provider>,
  );
  return [...document.querySelectorAll(".data thead .typecard")].map((card) =>
    [...card.querySelectorAll(":scope > span:not(.icon)")].map((line) => line.textContent),
  );
}

describe("target line of a column card", () => {
  it("names the stored type for Parquet and Arrow, as code", () => {
    expect(text("integer", "Int16", "parquet")).toEqual(["Stored in Parquet as INT32"]);
    expect(text("string", "Utf8", "arrow")).toEqual(["Stored in Arrow as Utf8"]);
    const [line] = targetLines("integer", "Int64", "parquet", false, t);
    expect(line).toEqual({ text: "Stored in Parquet as ", code: "INT64", after: "" });
  });

  it("says nothing for Parquet without a known stored type", () => {
    expect(text("integer", undefined, "parquet")).toEqual([]);
    expect(text("string", "Mystery", "parquet")).toEqual([]);
  });

  it.each([
    ["integer", "Excel stores it as a number"],
    ["float", "Excel stores it as a number"],
    ["string", "Excel stores it as text"],
    ["boolean", "Excel stores it as true or false"],
    ["date", "Excel stores it as a date"],
    ["timestamp", "Excel stores it as a date and time"],
    ["binary", "Excel stores it as text"],
    ["nested", "Excel stores it as text"],
  ] as [UiType, string][])("says how an Excel cell stores a %s column", (type, line) => {
    expect(text(type, undefined, "xlsx")).toEqual([line]);
  });

  it("names the app, not the file format, for an ODS sheet", () => {
    expect(text("date", undefined, "ods")).toEqual(["ODS stores it as a date"]);
  });

  it.each([
    ["integer", ["Written to CSV as a number"]],
    ["string", ["Written to CSV as text"]],
    ["boolean", ["Written to CSV as true or false"]],
    ["date", ["Written to CSV as an ISO date"]],
    ["timestamp", ["Written to CSV as an ISO date and time"]],
    ["binary", ["Written to CSV as base64 text, as shown", "CSV holds only text; base64 keeps every byte"]],
    ["nested", ["Written to CSV as JSON text, as shown", "CSV is flat, so each value is one line of JSON"]],
  ] as [UiType, string[]][])("says how a text target spells a %s column", (type, lines) => {
    expect(text(type, undefined, "csv")).toEqual(lines);
  });

  it("says every column is written as text when the file is read as text", () => {
    for (const type of ["integer", "date", "binary"] as UiType[])
      expect(text(type, undefined, "tsv", true)).toEqual(["Written to TSV as text"]);
  });

  it("adds no line for a target without typed storage, or for none", () => {
    expect(text("integer", "Int64", "jsonl")).toEqual([]);
    expect(text("integer", "Int64", "")).toEqual([]);
  });
});

describe("source line of a column card", () => {
  it("says where the type came from, by input format", () => {
    expect(sourceLines("csv", "integer", ["1"], false, t)).toEqual(["Guessed from the first 10,000 rows"]);
    expect(sourceLines("jsonl", "integer", ["1"], false, t)).toEqual(["Guessed from the first 10,000 rows"]);
    expect(sourceLines("parquet", "integer", ["1"], false, t)).toEqual(["From the file’s schema"]);
    expect(sourceLines("xlsx", "integer", ["1"], false, t)).toEqual(["Read from the sheet’s cells"]);
    expect(sourceLines("sqlite", "integer", ["1"], false, t)).toEqual([]);
  });

  it("says the values are kept as written when a guessed input is read as text", () => {
    expect(sourceLines("csv", "string", ["007"], true, t)).toEqual(["Kept exactly as written"]);
    expect(sourceLines("jsonl", "string", ["a"], true, t)).toEqual(["Guessed from the first 10,000 rows"]);
  });

  it("explains a text column of zero-padded numbers and one of times of day", () => {
    expect(sourceLines("csv", "string", ["007", null, "012"], false, t)).toEqual([
      "Guessed from the first 10,000 rows",
      "Leading zeros kept: stored as text",
    ]);
    expect(sourceLines("csv", "string", ["09:30", "17:45:10"], false, t)).toEqual([
      "Guessed from the first 10,000 rows: a time of day alone is text",
    ]);
    expect(sourceLines("csv", "integer", ["007"], false, t)).toEqual(["Guessed from the first 10,000 rows"]);
  });
});

describe("column card lines in the table", () => {
  const columns = [
    { name: "id", type: "integer", arrowType: "Int64" },
    { name: "zip", type: "string", arrowType: "Utf8" },
  ] as Inspection["columns"];
  const sample = [
    ["1", "007"],
    ["2", "012"],
  ];

  it("puts the target line, as code for a stored type, before the source line", () => {
    const [id, zip] = cardLines(info("csv", columns, sample), "parquet");
    expect(id).toEqual(["Guessed from the first 10,000 rows", "Stored in Parquet as INT64"]);
    expect(zip).toEqual(["Guessed from the first 10,000 rows", "Stored in Parquet as STRING", "Leading zeros kept: stored as text"]);
    expect([...document.querySelectorAll(".typecard [data-target] code")].map((code) => code.textContent)).toEqual(["INT64", "STRING"]);
  });

  it("rewrites both lines when the file is read as text for a text target", () => {
    const [id] = cardLines(info("csv", columns, sample), "csv", "en", true);
    expect(id).toEqual(["Kept exactly as written", "Written to CSV as text"]);
    expect(document.querySelector(".data")!.hasAttribute("data-all-text")).toBe(true);
  });

  it("ignores read-as-text for a file whose schema sets the types", () => {
    const [id] = cardLines(info("parquet", columns, sample), "csv", "en", true);
    expect(id).toEqual(["From the file’s schema", "Written to CSV as a number"]);
    expect(document.querySelector(".data")!.hasAttribute("data-all-text")).toBe(false);
  });

  it("isolates the stored type in Arabic because it carries the file's field names", () => {
    const nested = [{ name: "total", type: "nested", arrowType: "Struct<total (USD): Int32>" }] as Inspection["columns"];
    cardLines(info("arrow", nested, [["{}"]]), "arrow", "ar");
    const line = document.querySelector(".typecard [data-target]")!;
    expect(line.querySelector("code")!.textContent).toBe("Struct<total (USD): Int32>");
    expect(line.textContent).toContain("⁨Struct<total (USD): Int32>⁩");
  });

  it.each(CODES)("has a target line and a source line in %s", (lang) => {
    const [id] = cardLines(info("csv", columns, sample), "xlsx", lang);
    const tr = makeTranslator(lang);
    expect(id).toEqual([tr("typeSourceGuessed"), tr("cellStoresNumber", { app: "Excel" })]);
  });
});
