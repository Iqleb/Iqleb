import { describe, expect, it } from "vitest";
import type { PreviewBlock, PreviewBlockKind } from "./ipc.generated";
import { readingItems } from "./preview";

const block = (kind: PreviewBlockKind, text = "", level: number | null = null, page: number | null = null): PreviewBlock => ({
  kind,
  level,
  page,
  text,
});

describe("readingItems", () => {
  it("keeps headings, paragraphs and quotes, and groups lists, code and table rows", () => {
    expect(
      readingItems([
        block("heading", "Title", 1),
        block("paragraph", "Intro text."),
        block("listItem", "one", 1),
        block("listItem", "nested", 2),
        block("quote", "quoted"),
        block("code", "first line"),
        block("code", "second line"),
        block("tableRow", "a\tb"),
        block("tableRow", "1\t2"),
      ]),
    ).toEqual([
      { kind: "heading", level: 1, text: "Title" },
      { kind: "paragraph", text: "Intro text." },
      { kind: "list", items: [{ level: 1, text: "one" }, { level: 2, text: "nested" }] },
      { kind: "quote", text: "quoted" },
      { kind: "code", text: "first line\nsecond line" },
      { kind: "table", rows: [["a", "b"], ["1", "2"]] },
    ]);
  });

  it("labels each page of a document with several pages and folds scanned pages into runs", () => {
    expect(
      readingItems([
        block("paragraph", "Cover", null, 1),
        block("imagePage", "", null, 2),
        block("imagePage", "", null, 3),
        block("heading", "Results", 1, 4),
        block("paragraph", "Totals", null, 4),
        block("imagePage", "", null, 6),
      ]),
    ).toEqual([
      { kind: "page", page: 1 },
      { kind: "paragraph", text: "Cover" },
      { kind: "scanned", first: 2, last: 3 },
      { kind: "page", page: 4 },
      { kind: "heading", level: 1, text: "Results" },
      { kind: "paragraph", text: "Totals" },
      { kind: "scanned", first: 6, last: 6 },
    ]);
  });

  it("leaves out the page label when everything is on one page", () => {
    expect(readingItems([block("paragraph", "Only page", null, 1)])).toEqual([{ kind: "paragraph", text: "Only page" }]);
  });

  it("gives each picture the engine described a row of its own, in reading order", () => {
    expect(
      readingItems([block("image", "A chart of sales"), block("paragraph", "Intro"), block("image", " The team ")]),
    ).toEqual([
      { kind: "picture", text: "A chart of sales" },
      { kind: "paragraph", text: "Intro" },
      { kind: "picture", text: "The team" },
    ]);
  });

  it("draws no row for a picture the engine gave no words for", () => {
    expect(readingItems([block("paragraph", "Intro"), block("image", ""), block("image", "   ")])).toEqual([
      { kind: "paragraph", text: "Intro" },
    ]);
  });
});
