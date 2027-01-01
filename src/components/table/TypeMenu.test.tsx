import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import { AllTypesMenu } from "./AllTypesMenu";
import { TypeMenu, placeMenu, placeOnScreen } from "./TypeMenu";

afterEach(() => {
  cleanup();
  document.documentElement.removeAttribute("dir");
});

function showType(over: Partial<Parameters<typeof TypeMenu>[0]> = {}, lang: Lang = "en") {
  const onChoose = vi.fn();
  const onClose = vi.fn();
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <TypeMenu column="qty" current="int64" guessed="int64" anchor={{ x: 10, y: 10 }} within={null} onChoose={onChoose} onClose={onClose} {...over} />
    </I18nContext.Provider>,
  );
  return { onChoose, onClose };
}

const items = () => screen.getAllByRole("menuitemradio");
const drawn = () => screen.getByRole("menu").closest<HTMLElement>(".menu__pop")!;

describe("the column type menu", () => {
  it("is a menu named for its column with one radio per type the engine reads", () => {
    showType();
    expect(screen.getByRole("menu", { name: "Type of qty" }).querySelector(".menu__head")!.textContent).toBe("Type of qty");
    expect(items().map((item) => item.querySelector(".menu__label")!.textContent)).toEqual([
      "Text",
      "Whole number",
      "Decimal number",
      "True or false",
      "Date",
      "Date and time",
    ]);
  });

  it("checks the current type and marks the guessed one as detected, never on Text", () => {
    showType({ current: "date32", guessed: "int64" });
    expect(items().map((item) => item.getAttribute("aria-checked"))).toEqual(["false", "false", "false", "false", "true", "false"]);
    expect(items().map((item) => item.querySelector(".menu__hint")?.textContent ?? "")).toEqual(["", "Detected", "", "", "", ""]);
    cleanup();
    showType({ current: "text", guessed: "text" });
    expect(document.querySelector(".menu__hint")).toBeNull();
  });

  it("focuses the checked item and moves with the arrow keys, Home and End", () => {
    showType();
    const menu = screen.getByRole("menu");
    expect(document.activeElement).toBe(items()[1]);
    fireEvent.keyDown(menu, { key: "ArrowDown" });
    expect(document.activeElement).toBe(items()[2]);
    fireEvent.keyDown(menu, { key: "End" });
    expect(document.activeElement).toBe(items()[5]);
    fireEvent.keyDown(menu, { key: "ArrowDown" });
    expect(document.activeElement).toBe(items()[0]);
    fireEvent.keyDown(menu, { key: "ArrowUp" });
    expect(document.activeElement).toBe(items()[5]);
    fireEvent.keyDown(menu, { key: "Home" });
    expect(document.activeElement).toBe(items()[0]);
  });

  it("chooses on click and asks to close with focus on Escape", () => {
    const { onChoose, onClose } = showType();
    fireEvent.click(items()[4]);
    expect(onChoose).toHaveBeenCalledWith("date32");
    fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
    expect(onClose).toHaveBeenCalledWith(true);
  });

  it("asks to close with focus on Escape from anywhere", () => {
    const { onClose } = showType();
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(onClose).toHaveBeenCalledExactlyOnceWith(true);
  });

  it("follows its button when the stage changes its size", () => {
    let resized = () => {};
    const watched: Element[] = [];
    vi.stubGlobal("ResizeObserver", class {
      constructor(callback: () => void) {
        resized = callback;
      }
      observe(element: Element) {
        watched.push(element);
      }
      disconnect() {}
    });
    vi.spyOn(document.documentElement, "clientWidth", "get").mockReturnValue(1024);
    vi.spyOn(document.documentElement, "clientHeight", "get").mockReturnValue(640);
    const button = document.body.appendChild(document.createElement("button"));
    let at = 100;
    button.getBoundingClientRect = () => new DOMRect(at, 80, 24, 24);
    showType({ anchor: button });
    expect([drawn().style.left, drawn().style.top]).toEqual(["100px", "108px"]);
    expect(watched).toEqual([document.body]);
    at = 340;
    drawn().getBoundingClientRect = () => new DOMRect(100, 108, 0, 0);
    resized();
    expect([drawn().style.left, drawn().style.top]).toEqual(["340px", "108px"]);
    button.remove();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("closes with focus to its opener when anything outside scrolls, and without moving focus on a press", () => {
    const { onClose } = showType();
    fireEvent.scroll(document.body);
    expect(onClose).toHaveBeenLastCalledWith(true);
    onClose.mockClear();
    fireEvent.pointerDown(document.body);
    expect(onClose).toHaveBeenLastCalledWith(false);
    onClose.mockClear();
    fireEvent.pointerDown(items()[0]);
    fireEvent.scroll(screen.getByRole("menu"));
    expect(onClose).not.toHaveBeenCalled();
  });

  it("closes without taking focus back when a scroll comes after focus left the menu", () => {
    const { onClose } = showType();
    const elsewhere = document.body.appendChild(document.createElement("button"));
    elsewhere.focus();
    fireEvent.scroll(document.body);
    elsewhere.remove();
    expect(onClose).toHaveBeenCalledOnce();
    expect(onClose).toHaveBeenLastCalledWith(false);
  });

  it.each<[Lang, string]>([
    ["en", "If a value doesn’t fit, the whole column is read as text."],
    ["ar", "إذا كانت إحدى القيم لا تلائم النوع، يُقرأ العمود كله كنص."],
    ["es", "Si un valor no encaja, toda la columna se lee como texto."],
    ["fr", "Si une valeur ne convient pas, toute la colonne est lue comme du texte."],
  ])("ends in %s with a sentence that describes the menu and stands outside its list of items", (lang, sentence) => {
    showType({}, lang);
    const menu = screen.getByRole("menu");
    const foot = document.querySelector(".menu__pop")!.lastElementChild!;
    expect(foot.textContent).toBe(sentence);
    expect(menu.getAttribute("aria-describedby")).toBe(foot.id);
    expect(menu.contains(foot)).toBe(false);
  });

  it("reads in Arabic", () => {
    showType({}, "ar");
    expect(screen.getByRole("menu").getAttribute("aria-label")).toBe(makeTranslator("ar")("typeMenuOf", { column: "qty" }));
  });
});

describe("the all-columns menu", () => {
  function showAll(over: Partial<Parameters<typeof AllTypesMenu>[0]> = {}) {
    const onAll = vi.fn();
    const onColumn = vi.fn();
    render(
      <I18nContext.Provider value={makeTranslator("en")}>
        <AllTypesMenu mode="detected" detects column={null} anchor={{ x: 0, y: 0 }} within={null} onAll={onAll} onColumn={onColumn} onClose={vi.fn()} {...over} />
      </I18nContext.Provider>,
    );
    return { onAll, onColumn };
  }

  it("offers every column as text and detecting types, each with its hint", () => {
    const { onAll } = showAll();
    expect(screen.getByRole("menu", { name: "All columns" })).toBeTruthy();
    const [text, detect] = items();
    expect(text.textContent).toBe("Every column as textAs written");
    expect(detect.textContent).toBe("Detect typesNumbers, dates, true or false");
    expect(detect.getAttribute("aria-checked")).toBe("true");
    expect(screen.queryByRole("separator")).toBeNull();
    fireEvent.click(text);
    expect(onAll).toHaveBeenCalledWith(true);
    fireEvent.click(detect);
    expect(onAll).toHaveBeenLastCalledWith(false);
  });

  it("has no sentence of its own, because it names no single type", () => {
    showAll();
    expect(screen.getByRole("menu").hasAttribute("aria-describedby")).toBe(false);
    expect(document.querySelector(".menu__foot")).toBeNull();
  });

  it("checks neither item while a column is set by hand", () => {
    showAll({ mode: "perColumn" });
    expect(items().map((item) => item.getAttribute("aria-checked"))).toEqual(["false", "false"]);
  });

  it("adds the pointed column with a way to its own menu", () => {
    const { onColumn } = showAll({ column: { name: "qty", type: "Whole number", icon: "integer" } });
    expect(screen.getByRole("separator")).toBeTruthy();
    const change = screen.getByRole("menuitem");
    expect(change.textContent).toBe("Change type…Whole number");
    fireEvent.click(change);
    expect(onColumn).toHaveBeenCalledTimes(1);
  });
});

describe("what a table menu exposes to a screen reader", () => {
  const owned = (menu: HTMLElement) =>
    [...menu.children].filter((child) => child.getAttribute("aria-hidden") !== "true").map((child) => child.getAttribute("role"));

  it("names the column menu once and holds only items", () => {
    showType();
    expect(owned(screen.getByRole("menu", { name: "Type of qty" })).every((role) => role === "menuitemradio")).toBe(true);
  });

  it("groups the pointed column's part of the all-columns menu under the column's name", () => {
    render(
      <I18nContext.Provider value={makeTranslator("en")}>
        <AllTypesMenu
          mode="detected"
          detects
          column={{ name: "qty", type: "Whole number", icon: "integer" }}
          anchor={{ x: 0, y: 0 }}
          within={null}
          onAll={vi.fn()}
          onColumn={vi.fn()}
          onClose={vi.fn()}
        />
      </I18nContext.Provider>,
    );
    const menu = screen.getByRole("menu", { name: "All columns" });
    expect(owned(menu)).toEqual(["menuitemradio", "menuitemradio", "separator", "group"]);
    const group = screen.getByRole("group", { name: "qty" });
    expect(owned(group)).toEqual(["menuitem"]);
    expect(group.querySelector(".menu__head")!.textContent).toBe("qty");
    expect(screen.getByRole("menuitem").closest("[role=group]")).toBe(group);
  });
});

describe("the element a table menu is drawn in", () => {
  const drawnAt = (left: number, top: number, width: number, height: number) => new DOMRect(left, top, width, height);

  it("is the page's main landmark, at its anchor whatever that landmark is placed against", () => {
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      const { left, top } = this.style;
      if (this.matches(".menu__pop")) return drawnAt(30 + (parseFloat(left) || 0), 40 + (parseFloat(top) || 0), 200, 100);
      return this.matches(".filestage") ? drawnAt(0, 0, 1000, 1000) : drawnAt(0, 0, 0, 0);
    });
    vi.spyOn(document.documentElement, "clientWidth", "get").mockReturnValue(1000);
    vi.spyOn(document.documentElement, "clientHeight", "get").mockReturnValue(1000);
    const main = document.body.appendChild(document.createElement("main"));
    main.innerHTML = '<div class="filestage"><div class="data__scroll"></div></div>';
    showType({ within: main.querySelector<HTMLElement>(".data__scroll"), anchor: { x: 100, y: 100 } });
    expect(drawn().closest("main")).toBe(main);
    expect(drawn().getBoundingClientRect()).toMatchObject({ left: 100, top: 104 });
    cleanup();
    main.remove();
    vi.restoreAllMocks();
  });
});

describe("where a table menu opens", () => {
  const stage = { left: 100, right: 500, top: 50, bottom: 400 };
  const size = { width: 260, height: 200 };

  it("hangs under its opener from the opener's leading edge", () => {
    expect(placeMenu({ left: 120, right: 140, top: 60, bottom: 80 }, size, stage, false)).toEqual({ left: 120, top: 84 });
  });

  it("mirrors in right-to-left", () => {
    expect(placeMenu({ left: 420, right: 440, top: 60, bottom: 80 }, size, stage, true)).toEqual({ left: 180, top: 84 });
  });

  it("stays inside the stage at both edges and flips above when there is no room below", () => {
    expect(placeMenu({ left: 400, right: 420, top: 60, bottom: 80 }, size, stage, false).left).toBe(236);
    expect(placeMenu({ left: 110, right: 130, top: 60, bottom: 80 }, size, stage, true).left).toBe(104);
    expect(placeMenu({ left: 120, right: 140, top: 300, bottom: 320 }, size, stage, false).top).toBe(96);
  });

  it("ends at the stage's lower edge, near its opener, when there is room neither below nor above, and never starts over the stage", () => {
    const opener = { left: 120, right: 140, top: 160, bottom: 180 };
    expect(placeMenu(opener, { width: 260, height: 290 }, stage, false).top).toBe(106);
    expect(placeMenu(opener, { width: 260, height: 390 }, stage, false).top).toBe(54);
  });
});

describe("a table menu in a window shorter than its stage", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    document.querySelector(".filestage")?.remove();
  });

  it("is held by the stage's sides and by the window's top and bottom, and by the window alone without a stage", () => {
    const view = { left: 0, right: 512, top: 0, bottom: 320 };
    const stage = { left: 40, right: 420, top: 40, bottom: 377 };
    const opener = { left: 300, right: 320, top: 60, bottom: 80 };
    const size = { width: 260, height: 200 };
    const tall = { width: 260, height: 300 };
    expect(placeOnScreen(opener, size, stage, view, false)).toEqual({ left: 156, top: 84 });
    expect(placeOnScreen(opener, size, stage, view, true)).toEqual({ left: 60, top: 84 });
    expect(placeOnScreen(opener, tall, stage, view, false).top).toBe(16);
    expect(placeOnScreen(opener, { ...tall, height: 330 }, { ...stage, top: -60 }, view, false).top).toBe(4);
    expect(placeOnScreen(opener, size, undefined, view, false).left).toBe(248);
  });

  function topOf(menuHeight: number, y: number) {
    const stage = document.body.appendChild(document.createElement("div"));
    stage.className = "filestage";
    vi.spyOn(Element.prototype, "clientWidth", "get").mockReturnValue(512);
    vi.spyOn(Element.prototype, "clientHeight", "get").mockReturnValue(320);
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      return this === stage ? new DOMRect(8, 40, 486, 337) : new DOMRect(0, 0, 260, menuHeight);
    });
    showType({ anchor: { x: 80, y }, within: stage });
    return Number.parseFloat(drawn().style.top);
  }

  it("opens above its opener when it would pass the bottom of the window, though the stage goes on", () => {
    expect(topOf(120, 250)).toBe(126);
  });

  it("moves up to end inside the window when there is room for it neither below nor above", () => {
    expect(topOf(300, 170)).toBe(16);
  });
});
