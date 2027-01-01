import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { OutlineMarkContext } from "../../hooks/useInspect";
import { deck } from "../../testing/stageFixtures";
import { Stage } from "../../testing/stagePanels";
import { SLIDE_WINDOW_FROM, SlideMap } from "./SlideMap";

afterEach(cleanup);

const map = (slides: number, chosen: string | null, over: Parameters<typeof deck>[0] = {}) => (
  <Stage>
    <OutlineMarkContext.Provider value={chosen}>
      <SlideMap deck={deck({ slides, hiddenSlides: [], unsupported: [], ...over })} name="talk.pptx" />
    </OutlineMarkContext.Provider>
  </Stage>
);
const current = () => [...document.querySelectorAll("[data-outline-current]")].map((cell) => cell.getAttribute("data-outline-target"));

describe("the slide the outline chose", () => {
  it("is the one cell marked, and every cell can be led to", () => {
    render(map(24, "slide-9"));
    expect(document.querySelectorAll("[data-outline-target]")).toHaveLength(24);
    expect(current()).toEqual(["slide-9"]);
  });

  it("marks nothing when the outline chose nothing", () => {
    render(map(24, null));
    expect(current()).toEqual([]);
  });

  it("is drawn in a long map that draws only the slides in view", () => {
    const slides = SLIDE_WINDOW_FROM * 4;
    const view = render(map(slides, null));
    expect(document.querySelector(`[data-outline-target="slide-${slides}"]`)).toBeNull();
    view.rerender(map(slides, `slide-${slides}`));
    expect(current()).toEqual([`slide-${slides}`]);
    expect(document.querySelector(`[data-outline-target="slide-1"]`)).toBeNull();
  });

  it("is led to in a long map whose rows are taller, because one slide has three marks", () => {
    const unsupported = ["chart", "media"].map((kind) => ({ kind, count: 1, slides: [1] }));
    render(map(SLIDE_WINDOW_FROM * 4, "slide-1001", { hiddenSlides: [1], unsupported }));
    expect(document.querySelector(".slidemap")!.scrollTop).toBe((1000 / 8) * (92 + 8));
    expect(current()).toEqual(["slide-1001"]);
  });
});
