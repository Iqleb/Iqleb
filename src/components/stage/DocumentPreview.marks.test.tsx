import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { PreviewBlock } from "../../ipc.generated";
import { Stage } from "../../testing/stagePanels";
import { DocumentPreview, type ReadingMarks } from "./DocumentPreview";

afterEach(cleanup);

const block = (kind: PreviewBlock["kind"], text: string, page: number | null = null): PreviewBlock => ({ kind, text, level: null, page });
const show = (blocks: PreviewBlock[], marks?: ReadingMarks) =>
  render(
    <Stage>
      <DocumentPreview blocks={blocks} text="" marks={marks} />
    </Stage>,
  );
const pictures = () => [...document.querySelectorAll(".reading__picture")];
const markTexts = (root: ParentNode = document) => [...root.querySelectorAll(".kv__mark")].map((mark) => mark.textContent);

describe("the reading view's picture rows and marks", () => {
  it("draws one row for each picture, at its place, named as a picture with the engine's words", () => {
    show([block("image", "A chart of sales"), block("paragraph", "Intro"), block("image", "The team")]);
    expect(pictures().map((row) => row.textContent)).toEqual(["Picture A chart of sales", "Picture The team"]);
    expect([...document.querySelector(".document-preview")!.children].map((child) => child.className || child.tagName)).toEqual([
      "reading__picture",
      "P",
      "reading__picture",
    ]);
    expect(markTexts()).toEqual([]);
  });

  it("draws no picture row for a file whose pictures the engine did not describe", () => {
    show([block("paragraph", "Intro"), block("image", "")]);
    expect(pictures()).toEqual([]);
  });

  it("puts the picture mark on every picture row and nowhere else", () => {
    show([block("image", "One"), block("paragraph", "Body"), block("image", "Two")], { picture: "Picture left out" });
    expect(pictures().map((row) => markTexts(row))).toEqual([["Picture left out"], ["Picture left out"]]);
    expect(markTexts()).toHaveLength(2);
  });

  it("puts the scanned mark on the scanned page line and nowhere else", () => {
    show([block("paragraph", "Text", 1), block("imagePage", "", 2), block("paragraph", "More", 3)], { scanned: "Stays a picture" });
    const line = document.querySelector(".reading__scanned")!;
    expect(line.firstElementChild!.textContent).toBe("Page 2 is a scanned image");
    expect(markTexts(line)).toEqual(["Stays a picture"]);
    expect(markTexts()).toHaveLength(1);
    expect(line.querySelector(".kv__mark .icon")!.getAttribute("aria-hidden")).toBe("true");
  });

  it("draws no mark the caller did not ask for", () => {
    show([block("paragraph", "Text", 1), block("imagePage", "", 2), block("image", "Logo", 2)], { scanned: null, picture: null });
    expect(markTexts()).toEqual([]);
    expect(screen.getByText("Page 2 is a scanned image")).toBeTruthy();
  });
});
