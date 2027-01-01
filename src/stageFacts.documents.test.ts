import { describe, expect, it } from "vitest";
import { makeTranslator } from "./i18n";
import type { DesktopInspection } from "./ipc.generated";
import { colourWords, contentFacts, metaItems } from "./stageFacts";
import { inspection } from "./testing/inspection";

const t = makeTranslator("en");
const pdf = (over: Partial<NonNullable<DesktopInspection["pdf"]>> = {}) =>
  inspection({
    format: "pdf",
    family: "document",
    fileBytes: 2048,
    pdf: { pages: 12, positionedText: 0, tables: 3, images: 5, imageFallbackPages: 2, textPreview: "", diagnostics: [], ...over },
  });
const photo = (colorType: string, frames = 1, format: DesktopInspection["format"] = "png") =>
  inspection({ format, family: "image", fileBytes: 2048, image: { width: 4032, height: 3024, colorType, frames } });

describe("facts line of documents, PDFs and pictures", () => {
  it("reads a PDF as pages, size, tables, pictures and scanned pages", () => {
    expect(metaItems(pdf(), t)).toEqual(["PDF", "12 pages", "2.0 KB", "3 tables", "5 pictures", "2 scanned pages"]);
  });

  it("leaves out each PDF count that is zero", () => {
    expect(contentFacts(pdf({ tables: 0, images: 0, imageFallbackPages: 0 }), t)).toEqual(["12 pages"]);
    expect(contentFacts(pdf({ tables: 0, images: 0, imageFallbackPages: 1 }), t)).toEqual(["12 pages", "1 scanned page"]);
  });

  it("reads a picture as its pixel size, then what its colour type means", () => {
    expect(metaItems(photo("RGBA8"), t)).toEqual(["PNG", "4032 × 3024 px", "2.0 KB", "Has transparency"]);
    expect(metaItems(photo("RGB8"), t)).toEqual(["PNG", "4032 × 3024 px", "2.0 KB"]);
    expect(metaItems(photo("L8"), t)).toEqual(["PNG", "4032 × 3024 px", "2.0 KB", "Greyscale"]);
    expect(metaItems(photo("LA16"), t)).toEqual(["PNG", "4032 × 3024 px", "2.0 KB", "Greyscale", "Has transparency"]);
  });

  it("says a picture has transparency only for a colour type with an alpha channel", () => {
    const alpha = ["LA8", "RGBA8", "LA16", "RGBA16", "RGBA32F"];
    const opaque = ["L8", "RGB8", "L16", "RGB16", "RGB32F", "other"];
    for (const colorType of alpha) expect(colourWords(colorType, t), colorType).toContain("Has transparency");
    for (const colorType of opaque) expect(colourWords(colorType, t), colorType).not.toContain("Has transparency");
    expect(colourWords("other", t)).toEqual([]);
  });

  it("counts the pages of a TIFF and the frames of any other picture", () => {
    expect(contentFacts(photo("RGB8", 4, "tiff"), t)).toEqual(["4032 × 3024 px", "4 pages"]);
    expect(contentFacts(photo("RGB8", 12, "gif"), t)).toEqual(["4032 × 3024 px", "12 frames"]);
  });

  it("reads a document as its tables, pictures and the encoding it was read with", () => {
    const letter = inspection({
      format: "markdown",
      family: "document",
      document: { tables: 1, images: 2 } as NonNullable<DesktopInspection["document"]>,
      textReading: { delimiter: null, delimiterSource: "detected", encoding: "UTF-8", encodingSource: "detected" },
    });
    expect(metaItems(letter, t)).toEqual(["Markdown", "1 table", "2 pictures", "UTF-8"]);
    expect(metaItems(inspection({ format: "markdown", family: "document" }), t)).toEqual(["Markdown"]);
  });
});
