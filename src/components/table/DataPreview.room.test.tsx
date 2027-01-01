import { act, cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import type { DesktopInspection } from "../../ipc.generated";
import { DataPreview } from "./DataPreview";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const info = {
  format: "csv",
  family: "tabular",
  rowCount: 2,
  columns: [{ name: "id", type: "int64" }],
  sample: [["1"], ["2"]],
} as unknown as DesktopInspection;

describe("the room of a table", () => {
  it("shows that rows lie below as soon as something else takes its room, such as the terminal", () => {
    const watched: Element[] = [];
    let changed = () => {};
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(callback: () => void) {
          changed = callback;
        }
        observe(element: Element) {
          watched.push(element);
        }
        unobserve() {}
        disconnect() {}
      },
    );
    const { container } = render(
      <I18nContext.Provider value={makeTranslator("en")}>
        <DataPreview info={info} target="parquet" path="/d/orders.csv" />
      </I18nContext.Provider>,
    );
    const frame = container.querySelector(".data__frame")!;
    const scroller = container.querySelector(".data__scroll")!;
    expect(watched).toContain(scroller);
    expect(frame.hasAttribute("data-more-below")).toBe(false);
    vi.spyOn(scroller, "scrollHeight", "get").mockReturnValue(400);
    vi.spyOn(scroller, "clientHeight", "get").mockReturnValue(120);
    act(() => changed());
    expect(frame.hasAttribute("data-more-below")).toBe(true);
  });

  it("tells its fades how much room the scroll bars take", () => {
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(512);
    vi.spyOn(Element.prototype, "clientWidth", "get").mockReturnValue(500);
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(197);
    vi.spyOn(Element.prototype, "clientHeight", "get").mockReturnValue(187);
    const { container } = render(
      <I18nContext.Provider value={makeTranslator("en")}>
        <DataPreview info={info} target="parquet" path="/d/orders.csv" />
      </I18nContext.Provider>,
    );
    const { style } = container.querySelector<HTMLElement>(".data__frame")!;
    expect([style.getPropertyValue("--bar-w"), style.getPropertyValue("--bar-h")]).toEqual(["12px", "10px"]);
  });
});
