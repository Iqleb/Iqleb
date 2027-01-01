import { cleanup, fireEvent, render, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { makeTranslator } from "../../i18n";
import { LivePanel, inspector, openAllSettings, ready, settingRows } from "../../testing/settingsTab";

afterEach(cleanup);

const t = makeTranslator("en");
const field = () => within(inspector()!).getByRole("textbox", { name: t("inspectFind") }) as HTMLInputElement;
const find = (query: string) => fireEvent.change(field(), { target: { value: query } });
const visible = () => settingRows().filter((row) => !row.hidden).map((row) => row.dataset.setting);
const groups = () =>
  [...inspector()!.querySelectorAll<HTMLElement>("[data-group]")].filter((group) => !group.hidden).map((group) => group.dataset.group);

function show() {
  render(<LivePanel phase={ready({ format: "csv" })} />);
  openAllSettings();
}

describe("Find a setting", () => {
  it("is a text field named Find a setting", () => {
    show();
    expect(field().type).toBe("text");
    expect(field().placeholder).toBe(t("inspectFind"));
  });

  it("keeps the rows whose visible text holds the query, whatever its case, and hides a group left empty", () => {
    show();
    expect(groups()).toEqual(["input", "output", "saving"]);
    find("COMPRESS");
    expect(visible()).toEqual(["codec"]);
    expect(groups()).toEqual(["output"]);
    find("comment");
    expect(visible()).toEqual(["comment"]);
    expect(groups()).toEqual(["input"]);
    find("  ");
    expect(visible()).toHaveLength(settingRows().length);
    expect(groups()).toEqual(["input", "output", "saving"]);
  });

  it("matches the words of a control's choices as well as its label", () => {
    show();
    find("snappy");
    expect(visible()).toEqual(["codec"]);
  });

  it("says that no setting matches, in a region that stands on the page before its words, and takes the sentence away when one does", () => {
    show();
    const region = inspector()!.querySelector(".inspect__settings > [role=status]")!;
    expect([region.textContent, region.className]).toEqual(["", "visually-hidden"]);
    find("zebra");
    expect(visible()).toEqual([]);
    expect(groups()).toEqual([]);
    expect([region.textContent, region.className]).toEqual([t("inspectNoMatch", { query: "zebra" }), "inspect__note"]);
    find("compress");
    expect([region.textContent, region.className]).toEqual(["", "visually-hidden"]);
    expect(visible()).toEqual(["codec"]);
  });

  it("keeps focus in the field while the list changes", () => {
    show();
    field().focus();
    find("zebra");
    expect(document.activeElement).toBe(field());
    find("");
    expect(document.activeElement).toBe(field());
  });

  it("is cleared when Inspect closes", () => {
    show();
    find("compress");
    fireEvent.click(within(inspector()!).getByRole("button", { name: t("inspectClose") }));
    expect(inspector()).toBeNull();
    openAllSettings();
    expect(field().value).toBe("");
    expect(visible()).toHaveLength(settingRows().length);
  });
});
