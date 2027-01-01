import { render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ConvertingFace } from "./components/bar/ActionBar";
import { I18nContext } from "./hooks/useI18n";
import { makeTranslator } from "./i18n";
import { reserveDockSpace } from "./dockReserve";
import shellCss from "./styles/shell.css?raw";

const components = import.meta.glob<string>(["./components/**/*.tsx", "!./components/**/*.test.tsx"], {
  query: "?raw",
  import: "default",
  eager: true,
});

let resize: () => void = () => {};
const disconnect = vi.fn();
const observe = vi.fn();

beforeEach(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(callback: () => void) {
        resize = callback;
      }
      observe = observe;
      disconnect = disconnect;
    },
  );
});

const size = (element: HTMLElement, side: "offsetHeight" | "clientHeight", value: number) =>
  Object.defineProperty(element, side, { configurable: true, value });

function dockIn(app: HTMLElement, height: number) {
  const dock = document.createElement("div");
  size(dock, "offsetHeight", height);
  app.append(dock);
  return dock;
}

afterEach(() => {
  vi.unstubAllGlobals();
  disconnect.mockClear();
  observe.mockClear();
  document.body.replaceChildren();
});

describe("the scroll reserve follows the dock's height", () => {
  it("sets --dock-h on main.app to the dock's height whenever it resizes", () => {
    const app = document.body.appendChild(document.createElement("main"));
    app.className = "app";
    const dock = dockIn(app, 145);
    const release = reserveDockSpace(dock);
    expect(observe).toHaveBeenCalledWith(dock);
    resize();
    expect(app.style.getPropertyValue("--dock-h")).toBe("145px");
    Object.defineProperty(dock, "offsetHeight", { configurable: true, value: 97 });
    resize();
    expect(app.style.getPropertyValue("--dock-h")).toBe("97px");
    release?.();
    expect(disconnect).toHaveBeenCalledOnce();
    expect(app.style.getPropertyValue("--dock-h")).toBe("");
  });

  it("writes the height at once, so a control that takes the focus in the same step does not stay behind the dock", () => {
    const app = document.body.appendChild(document.createElement("main"));
    app.className = "app";
    reserveDockSpace(dockIn(app, 139));
    expect(app.style.getPropertyValue("--dock-h")).toBe("139px");
  });

  it("writes --dock-h on the enclosing stage so the terminal island can make room for the dock", () => {
    const stage = document.body.appendChild(document.createElement("div"));
    stage.className = "stage";
    const app = stage.appendChild(document.createElement("main"));
    app.className = "app";
    const release = reserveDockSpace(dockIn(app, 139));
    resize();
    expect(stage.style.getPropertyValue("--dock-h")).toBe("139px");
    expect(app.style.getPropertyValue("--dock-h")).toBe("");
    release?.();
    expect(stage.style.getPropertyValue("--dock-h")).toBe("");
  });

  it("leaves a dock outside main.app alone", () => {
    const dock = dockIn(document.body, 145);
    expect(reserveDockSpace(dock)).toBeUndefined();
  });

  it("lets the dock flow while it leaves no room for a control, and pins it again when there is room", () => {
    const app = document.body.appendChild(document.createElement("main"));
    app.className = "app";
    const dock = dockIn(app, 213);
    size(app, "clientHeight", 248);
    reserveDockSpace(dock);
    expect(observe).toHaveBeenCalledWith(app);
    resize();
    expect(dock.hasAttribute("data-flows")).toBe(true);
    size(app, "clientHeight", 249);
    resize();
    expect(dock.hasAttribute("data-flows")).toBe(false);
  });

  it("keeps the focused control of a dock in view when the dock starts to flow", () => {
    const app = document.body.appendChild(document.createElement("main"));
    app.className = "app";
    const dock = dockIn(app, 160);
    size(app, "clientHeight", 248);
    const button = dock.appendChild(document.createElement("button"));
    const into = vi.fn();
    button.scrollIntoView = into;
    button.focus();
    reserveDockSpace(dock);
    resize();
    expect(into).not.toHaveBeenCalled();
    size(dock, "offsetHeight", 363);
    resize();
    expect(into).toHaveBeenCalledExactlyOnceWith({ block: "nearest" });
  });

  it("keeps the focused control in view when a dock that already flows grows", () => {
    const app = document.body.appendChild(document.createElement("main"));
    app.className = "app";
    const dock = dockIn(app, 219);
    size(app, "clientHeight", 248);
    const button = dock.appendChild(document.createElement("button"));
    const into = vi.fn();
    button.scrollIntoView = into;
    reserveDockSpace(dock);
    resize();
    expect(into).not.toHaveBeenCalled();
    button.focus();
    size(dock, "offsetHeight", 371);
    resize();
    expect(into).toHaveBeenCalledExactlyOnceWith({ block: "nearest" });
  });

  it("brings the focused control of the stage back into view when the dock grows over it", () => {
    const app = document.body.appendChild(document.createElement("main"));
    app.className = "app";
    size(app, "clientHeight", 288);
    const box = app.appendChild(document.createElement("input"));
    const dock = dockIn(app, 49);
    const into = vi.fn();
    box.scrollIntoView = into;
    box.getBoundingClientRect = () => new DOMRect(0, 195, 16, 20);
    dock.getBoundingClientRect = () => new DOMRect(0, 288 - dock.offsetHeight, 400, dock.offsetHeight);
    reserveDockSpace(dock);
    size(dock, "offsetHeight", 133);
    resize();
    expect(into).not.toHaveBeenCalled();
    box.focus();
    resize();
    expect(into).toHaveBeenCalledExactlyOnceWith({ block: "nearest" });
    size(dock, "offsetHeight", 73);
    resize();
    expect(into).toHaveBeenCalledOnce();
  });

  it("leaves a focused control alone that is higher than the room above the dock", () => {
    const app = document.body.appendChild(document.createElement("main"));
    app.className = "app";
    size(app, "clientHeight", 288);
    const list = app.appendChild(document.createElement("div"));
    list.tabIndex = 0;
    const dock = dockIn(app, 88);
    const into = vi.fn();
    list.scrollIntoView = into;
    list.getBoundingClientRect = () => new DOMRect(0, 20, 400, 201);
    dock.getBoundingClientRect = () => new DOMRect(0, 200, 400, 88);
    list.focus();
    reserveDockSpace(dock);
    resize();
    expect(into).not.toHaveBeenCalled();
  });

  it("measures the action bar while a conversion runs", () => {
    const app = document.body.appendChild(document.createElement("main"));
    app.className = "app";
    render(
      <I18nContext.Provider value={makeTranslator("en")}>
        <ConvertingFace operationId="op" percent={10} stageKey="rows" title="Converting" progressName="Converting a.csv" detail={null} note="note" cancelRequested={false} onCancel={() => {}} />
      </I18nContext.Provider>,
      { container: app },
    );
    resize();
    expect(app.style.getPropertyValue("--dock-h")).toBe("0px");
  });

  it("wires the action bar to the reserve", () => {
    const rows = Object.values(components).flatMap(
      (source) => source.match(/<div className="bar"[^>]*>/g) ?? [],
    );
    expect(rows.length).toBe(1);
    for (const row of rows) expect(row).toContain("ref={reserveDockSpace}");
  });

  it("keeps focused controls clear of the measured dock", () => {
    expect(shellCss).toMatch(/scroll-padding-block-end:\s*calc\(var\(--dock-h, 0px\) \+ var\(--s-3xs\)\);/);
  });

  it("keeps the ring of a control whole at the upper edge when the stage scrolls back up", () => {
    expect(shellCss).toMatch(/\.app \{[^}]*scroll-padding-block-start:\s*calc\(var\(--focus-w\) \+ var\(--focus-offset\)\);/);
  });
});
