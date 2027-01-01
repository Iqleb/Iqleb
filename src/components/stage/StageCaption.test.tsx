import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { StageCaption } from "./StageCaption";

afterEach(cleanup);

describe("stage caption", () => {
  it("draws one item per fact in a caption paragraph", () => {
    const { container } = render(<StageCaption items={["First 3 cues", "read as UTF-8"]} />);
    const caption = container.querySelector("p.data__caption.stagecap")!;
    expect([...caption.children].map((item) => [item.tagName, item.textContent])).toEqual([
      ["SPAN", "First 3 cues"],
      ["SPAN", "read as UTF-8"],
    ]);
  });

  it.each([
    ["en", ["The whole file, as it was read"]],
    ["en", ["Tables found from the layout of each page", "First 2 of 5 tables", "first 3 rows of each"]],
    ["ar", ["جداول عُثر عليها من تخطيط كل صفحة", "أول 2 من أصل 5 من الجداول", "الصف الأول من كل جدول"]],
  ])("reads each part as a paragraph of its own (%s, %j)", (_, items) => {
    render(<StageCaption items={items} />);
    expect(screen.getAllByRole("paragraph").map((part) => part.textContent)).toEqual(items);
  });

  it("draws nothing without items", () => {
    expect(render(<StageCaption items={[]} />).container.innerHTML).toBe("");
  });
});
