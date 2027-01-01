import { act, cleanup, fireEvent, render, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { MESSAGES, makeTranslator, type Lang } from "../../i18n";
import { SETTINGS, isDrawn } from "../../settingsRegistry";
import { LivePanel, inspector, openAllSettings, ready, settingRows } from "../../testing/settingsTab";

afterEach(cleanup);

const t = makeTranslator("en");
const footer = (lang: Lang = "en") => inspector(lang)!.querySelector<HTMLElement>(".inspect__why")!;
const row = (id: string) => settingRows().find((item) => item.dataset.setting === id)!;
const control = (id: string) => row(id).querySelector<HTMLElement>("select, input")!;
const registry = (id: string) => SETTINGS.filter(isDrawn).find((item) => item.id === id)!;
const current = () => settingRows().filter((item) => item.hasAttribute("data-current")).map((item) => item.dataset.setting);

function show(lang: Lang = "en") {
  render(<LivePanel phase={ready({ format: "csv" })} lang={lang} />);
  openAllSettings(lang);
}

describe("the why footer", () => {
  it("asks for a setting until one is pointed at or focused, and is not a live region", () => {
    show();
    expect(footer().textContent).toBe(t("inspectWhyHint"));
    expect(footer().getAttribute("aria-live")).toBe("off");
    expect(current()).toEqual([]);
  });

  it.each(["codec", "quote", "rowGroupSize", "saveTo"])("shows the label, the why and the flags of %s when it is pointed at", (id) => {
    show();
    fireEvent.mouseOver(control(id));
    const { label, why, flags } = registry(id);
    expect(footer().querySelector("strong")!.textContent).toBe(t(label));
    expect(footer().querySelector("span")!.textContent).toBe(t(why));
    expect([...footer().querySelectorAll("code")].map((flag) => flag.textContent)).toEqual([...flags]);
    expect(current()).toEqual([id]);
  });

  it("follows keyboard focus from one setting to the next", () => {
    show();
    fireEvent.focus(control("separator"));
    expect(footer().querySelector("strong")!.textContent).toBe(t("delimiter"));
    expect(current()).toEqual(["separator"]);
    fireEvent.focus(control("codec"));
    expect(footer().querySelector("strong")!.textContent).toBe(t("compression"));
    expect(footer().textContent).toContain(t("whyCodec"));
    expect(footer().textContent).toContain("--codec");
    expect(current()).toEqual(["codec"]);
  });

  it("keeps the focused setting in view when its explanation takes more room, and leaves it alone for the pointer", () => {
    const scrolled = vi.fn();
    Element.prototype.scrollIntoView = function into(this: Element) {
      scrolled(this.getAttribute("data-setting"));
    };
    show();
    scrolled.mockClear();
    act(() => control("separator").focus());
    expect(scrolled.mock.calls).toEqual([["separator"]]);
    fireEvent.mouseOver(control("codec"));
    expect(scrolled).toHaveBeenCalledTimes(1);
    Reflect.deleteProperty(Element.prototype, "scrollIntoView");
  });

  it("keeps the last setting when the pointer leaves the list", () => {
    show();
    fireEvent.mouseOver(control("codec"));
    fireEvent.mouseOver(inspector()!.querySelector(".inspect__caption")!);
    expect(footer().querySelector("strong")!.textContent).toBe(t("compression"));
  });

  it("writes the flags left to right in a monospace run of their own", () => {
    show("ar");
    fireEvent.focus(control("codec"));
    const flag = footer("ar").querySelector("code")!;
    expect(flag.getAttribute("dir")).toBe("ltr");
    expect(footer("ar").querySelector("span")!.textContent).toBe(MESSAGES.ar.whyCodec);
  });

  it("describes every control by the why of its setting, beside what already described it", () => {
    show();
    for (const item of settingRows()) {
      const why = t(registry(item.dataset.setting!).why);
      for (const input of item.querySelectorAll("select, input")) {
        const said = input.getAttribute("aria-describedby")!.split(" ").map((id) => document.getElementById(id)!);
        expect(said.every(Boolean), item.dataset.setting).toBe(true);
        expect(said.filter((node) => node.textContent === why), item.dataset.setting).toHaveLength(1);
      }
    }
    const separator = within(row("separator")).getByLabelText(t("delimiter"));
    expect(separator.getAttribute("aria-describedby")!.split(" ").length).toBeGreaterThan(1);
  });
});
