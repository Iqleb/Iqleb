import { cleanup, fireEvent, render, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { makeTranslator, type Lang } from "../../i18n";
import type { SettingValues } from "../../settingsRegistry";
import { defaults } from "../../testing/inspection";
import { LivePanel, chooseLevel, inspector, openAllSettings, ready, settingRows } from "../../testing/settingsTab";

afterEach(cleanup);

const t = makeTranslator("en");
const HAND: Partial<SettingValues> = {
  codec: "zstd",
  rowGroupSize: "5000",
  dialect: { ...defaults().dialect, delimiter: ";", quote: "'" },
};
const dots = () => settingRows().filter((row) => row.hasAttribute("data-set")).map((row) => row.dataset.setting);
const caption = (lang: Lang = "en") => inspector(lang)!.querySelector(".inspect__caption")!.lastElementChild!.textContent;
const reset = () => within(inspector()!).queryByRole("button", { name: t("inspectResetAll") });

function show(start: Partial<SettingValues> = HAND, lang: Lang = "en") {
  render(<LivePanel phase={ready({ format: "csv" })} start={start} lang={lang} />);
  openAllSettings(lang);
}

describe("settings set by hand in the Settings tab", () => {
  it("marks each one with the dot and says so in words, and counts as many as it marks", () => {
    show();
    expect(dots().sort()).toEqual(["codec", "quote", "rowGroupSize", "separator"]);
    expect(caption()).toBe("4 set by you");
    for (const row of settingRows()) {
      const said = row.querySelector(".visually-hidden")?.textContent ?? null;
      expect(said, row.dataset.setting).toBe(row.hasAttribute("data-set") ? t("setByYou") : null);
    }
  });

  it("counts none and offers no Reset all when every setting is at its default", () => {
    show({});
    expect(dots()).toEqual([]);
    expect(caption()).toBe("0 set by you");
    expect(reset()).toBeNull();
  });

  it("follows a control as it leaves and returns to its default", () => {
    show({});
    const codec = within(inspector()!).getByLabelText(t("compression"));
    fireEvent.change(codec, { target: { value: "zstd" } });
    expect(dots()).toEqual(["codec"]);
    expect(caption()).toBe("1 set by you");
    expect(reset()).toBeTruthy();
    fireEvent.change(within(inspector()!).getByLabelText(new RegExp(t("compression"))), { target: { value: "snappy" } });
    expect(dots()).toEqual([]);
    expect(reset()).toBeNull();
  });

  it("keeps a hand-set setting in Everyday", () => {
    show();
    chooseLevel("everyday");
    expect(settingRows().map((row) => row.dataset.setting)).toEqual(expect.arrayContaining(["quote", "rowGroupSize"]));
    expect(settingRows().map((row) => row.dataset.setting)).not.toContain("escape");
  });

  it("puts every hand-set setting back with Reset all, takes the button away and moves focus to Find", () => {
    show();
    fireEvent.click(reset()!);
    expect(dots()).toEqual([]);
    expect(caption()).toBe("0 set by you");
    expect(reset()).toBeNull();
    expect(document.activeElement).toBe(within(inspector()!).getByRole("textbox", { name: t("inspectFind") }));
    const panel = within(inspector()!);
    expect((panel.getByLabelText(t("compression")) as HTMLSelectElement).value).toBe("snappy");
    expect((panel.getByLabelText(t("delimiter")) as HTMLInputElement).value).toBe("");
    expect((panel.getByLabelText(t("quote")) as HTMLInputElement).value).toBe("");
  });

  it("counts with the plural form each language needs", () => {
    show(HAND, "ar");
    expect(caption("ar")).toBe(makeTranslator("ar")("inspectSetCount", { count: 4 }));
    cleanup();
    show({ codec: "zstd" }, "fr");
    expect(caption("fr")).toBe(makeTranslator("fr")("inspectSetCount", { count: 1 }));
  });
});
