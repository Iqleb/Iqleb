import { afterEach, describe, expect, it, vi } from "vitest";
import { cycleRegion } from "./regions";

function mount(html: string) {
  document.body.innerHTML = html;
}

afterEach(() => {
  document.body.innerHTML = "";
  vi.restoreAllMocks();
  Reflect.deleteProperty(HTMLElement.prototype, "checkVisibility");
});

function hide(...ids: string[]) {
  HTMLElement.prototype.checkVisibility = function (this: HTMLElement) {
    return !ids.includes(this.id);
  };
}

const SHELL = [
  '<header data-region="topbar"><button id="help">Help</button><button id="min" tabindex="-1">Minimize</button></header>',
  '<main data-region="stage"><button id="choose">Choose</button></main>',
  '<footer data-region="status"><span>Ready</span></footer>',
].join("");

describe("cycleRegion", () => {
  it("goes past a width handle to the region's first control", () => {
    mount('<aside data-region="panel"><div id="handle" role="separator" tabindex="0"></div><button id="close">Close</button></aside>');
    cycleRegion(1);
    expect(document.activeElement?.id).toBe("close");
  });

  it("starts at the first region going forward and at the last going back", () => {
    mount(SHELL);
    cycleRegion(1);
    expect(document.activeElement?.id).toBe("help");
    (document.activeElement as HTMLElement).blur();
    cycleRegion(-1);
    expect(document.activeElement?.getAttribute("data-region")).toBe("status");
  });

  it("moves through the regions in order and wraps both ways", () => {
    mount(SHELL);
    document.getElementById("help")!.focus();
    cycleRegion(1);
    expect(document.activeElement?.id).toBe("choose");
    cycleRegion(1);
    expect(document.activeElement?.getAttribute("data-region")).toBe("status");
    cycleRegion(1);
    expect(document.activeElement?.id).toBe("help");
    cycleRegion(-1);
    expect(document.activeElement?.getAttribute("data-region")).toBe("status");
    cycleRegion(-1);
    expect(document.activeElement?.id).toBe("choose");
  });

  it("focuses a region with nothing focusable in it without adding a tab stop", () => {
    mount(SHELL);
    document.getElementById("choose")!.focus();
    cycleRegion(1);
    expect(document.activeElement?.getAttribute("tabindex")).toBe("-1");
  });

  it("skips controls that are out of the tab order and disabled ones", () => {
    mount('<header data-region="topbar"><button tabindex="-1">a</button><button disabled>b</button><button id="c">c</button></header>');
    cycleRegion(1);
    expect(document.activeElement?.id).toBe("c");
  });

  it("skips a control that is not rendered", () => {
    mount('<header data-region="topbar"><button id="new">New</button><button id="help">Help</button></header>');
    hide("new");
    cycleRegion(1);
    expect(document.activeElement?.id).toBe("help");
  });

  it("focuses the region when none of its controls is rendered", () => {
    mount('<header data-region="topbar"><button id="new">New</button></header>');
    hide("new");
    cycleRegion(1);
    expect(document.activeElement?.getAttribute("data-region")).toBe("topbar");
  });

  it("goes past a control that keeps its place but is not shown", () => {
    mount('<main data-region="stage"><button style="visibility: hidden">Open files</button></main>');
    HTMLElement.prototype.checkVisibility = function (this: HTMLElement, options) {
      return !options?.visibilityProperty || this.style.visibility !== "hidden";
    };
    cycleRegion(1);
    expect(document.activeElement?.getAttribute("data-region")).toBe("stage");
  });

  it.each([
    ["covered", () => document.getElementById("under")!.setAttribute("inert", "")],
    ["not drawn", () => hide("stage", "choose")],
  ])("goes past a region that is %s, both ways", (_, take) => {
    mount(
      [
        '<header data-region="topbar"><button id="help">Help</button></header>',
        '<div id="under"><main id="stage" data-region="stage"><button id="choose">Choose</button></main></div>',
        '<aside data-region="panel"><button id="close">Close</button></aside>',
      ].join(""),
    );
    take();
    document.getElementById("help")!.focus();
    cycleRegion(1);
    expect(document.activeElement?.id).toBe("close");
    cycleRegion(-1);
    expect(document.activeElement?.id).toBe("help");
  });

  it("does nothing without regions", () => {
    mount("<button>only</button>");
    cycleRegion(1);
    expect(document.activeElement).toBe(document.body);
  });
});
