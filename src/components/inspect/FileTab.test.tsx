import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import type { DesktopInspection } from "../../ipc.generated";
import { inspection, picture } from "../../testing/inspection";
import { FileTab } from "./FileTab";

afterEach(cleanup);

const STATS = { nullCount: 0, min: null, max: null, distinct: 2, distinctExact: true };
const columns = [
  { name: "name", type: "string", arrowType: "Utf8", stats: STATS },
  { name: "price", type: "integer", arrowType: "Int64", stats: STATS },
] as DesktopInspection["columns"];
const csv = inspection({
  columns,
  rowCount: 1200,
  fileBytes: 2048,
  textReading: { delimiter: ";", delimiterSource: "detected", encoding: "windows-1252", encodingSource: "chosen" },
});

function rows(info: DesktopInspection, path = "/data/in/prices.csv", lang: Lang = "en") {
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <FileTab path={path} info={info} />
    </I18nContext.Provider>,
  );
  const found: [string, string[]][] = [];
  for (const cell of document.querySelectorAll(".inspect__facts > *")) {
    if (cell.tagName === "DT") found.push([cell.textContent ?? "", []]);
    else found[found.length - 1][1].push(cell.textContent ?? "");
  }
  return found;
}

describe("the File tab", () => {
  it("lists the name, folder, size and format, then how a CSV was read with the source of its encoding and separator", () => {
    expect(rows(csv)).toEqual([
      ["Name", ["prices.csv"]],
      ["Folder", ["/data/in"]],
      ["Size", ["2.0 KB"]],
      ["Format", ["CSV"]],
      ["Read as", ["Text encoding: windows-1252 (chosen by you)", "Separator: semicolons (detected)", "1,200 rows", "2 columns"]],
    ]);
    expect(screen.getByText("Iqleb only reads this file. It is never changed.")).toBeTruthy();
  });

  it.each([
    ["declared", "declared by the file"],
    ["default", "the default"],
  ] as const)("names a %s source", (source, words) => {
    const info = inspection({ columns, textReading: { delimiter: ",", delimiterSource: source, encoding: "UTF-8", encodingSource: source } });
    const read = rows(info).at(-1)![1];
    expect(read.slice(0, 2)).toEqual([`Text encoding: UTF-8 (${words})`, `Separator: commas (${words})`]);
  });

  it("has no row for a fact the inspection does not carry", () => {
    expect(rows(inspection({ format: "markdown", family: "document" }), "notes.md")).toEqual([
      ["Name", ["notes.md"]],
      ["Format", ["Markdown"]],
    ]);
  });

  it("has no separator fact when the reading names none, and no sheet fact without a sheet", () => {
    const info = inspection({ format: "json", columns, textReading: { delimiter: null, delimiterSource: "default", encoding: "UTF-8", encodingSource: "detected" } });
    expect(rows(info, "/d/a.json").at(-1)).toEqual(["Read as", ["Text encoding: UTF-8 (detected)", "2 columns"]]);
  });

  it("names the sheet that was read, or the table of a database", () => {
    expect(rows(inspection({ format: "xlsx", columns, rowCount: 3, inspectedSheet: "Q1" }), "/d/book.xlsx").at(-1)).toEqual([
      "Read as",
      ["Sheet: Q1", "3 rows", "2 columns"],
    ]);
    cleanup();
    expect(rows(inspection({ format: "sqlite", columns, rowCount: 3, inspectedSheet: "orders" }), "/d/shop.db").at(-1)![1][0]).toBe("Table: orders");
  });

  it("reads back pages, picture size and colour type, and duration exactly as the header facts give them", () => {
    const pdf = inspection({
      format: "pdf",
      family: "document",
      pdf: { pages: 9, positionedText: 0, tables: 0, images: 0, imageFallbackPages: 0, textPreview: "", diagnostics: [] },
    });
    expect(rows(pdf, "/d/a.pdf").at(-1)).toEqual(["Read as", ["9 pages"]]);
    cleanup();
    expect(rows(inspection({ format: "png", family: "image", image: picture }), "/d/a.png").at(-1)).toEqual(["Read as", ["800 × 600 px"]]);
    cleanup();
    const audio = { durationSeconds: 75, sampleRate: 44100, channels: 2, bitDepth: null } as DesktopInspection["audio"];
    expect(rows(inspection({ format: "wav", family: "audio", audio }), "/d/a.wav").at(-1)![1][0]).toBe("1:15");
  });

  it("keeps a Windows folder with its own separator, left to right, and isolates the name", () => {
    rows(csv, "C:\\Users\\Me\\ملفات\\طلبات.csv", "ar");
    const folder = document.querySelector(".inspect__facts span[dir=ltr]")!;
    expect(folder.textContent).toBe("C:\\Users\\Me\\ملفات");
    expect(document.querySelector(".inspect__facts bdi")!.textContent).toBe("طلبات.csv");
  });

  it("shows no folder row for a bare file name", () => {
    expect(rows(csv, "prices.csv").map(([label]) => label)).toEqual(["Name", "Size", "Format", "Read as"]);
  });
});
