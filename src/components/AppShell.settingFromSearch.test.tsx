import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { makeTranslator } from "../i18n";
import type { SettingValues } from "../settingsRegistry";
import { LivePanel, inspector, ready } from "../testing/settingsTab";

HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
  this.setAttribute("open", "");
};

afterEach(cleanup);

const t = makeTranslator("en");
const input = () => screen.getByRole("combobox", { name: t("searchPlaceholder") }) as HTMLInputElement;
const search = (query: string) => {
  fireEvent.keyDown(window, { key: "k", code: "KeyK", ctrlKey: true });
  fireEvent.change(input(), { target: { value: query } });
};
const choose = (query: string) => {
  search(query);
  fireEvent.keyDown(input(), { key: "Enter", code: "Enter" });
};
const adjust = () => document.querySelector<HTMLElement>(".adjust[role=dialog]");
const row = (root: HTMLElement, id: string) => root.querySelector<HTMLElement>(`[data-setting="${id}"]`)!;
const level = () => within(inspector()!).getByRole("radio", { checked: true }).textContent;

function show(start: Partial<SettingValues> = {}) {
  render(<LivePanel phase={ready({ format: "csv" })} start={start} />);
}

describe("a setting chosen from the search", () => {
  it("lists every setting of the route by its label, with its group", () => {
    show();
    search("setting output");
    const options = screen.getAllByRole("option").map((option) => option.textContent);
    expect(options).toEqual(expect.arrayContaining([expect.stringContaining(t("compression")), expect.stringContaining(t("settingRowGroupSize"))]));
    expect(options.join("\n")).toContain(t("paletteSetting", { group: t("groupOutput") }));
  });

  it("opens Adjust on an everyday row and gives it focus", () => {
    show();
    choose("compression setting");
    expect(screen.queryByRole("dialog", { name: t("search") })).toBeNull();
    expect(inspector()).toBeNull();
    expect(row(adjust()!, "codec").contains(document.activeElement)).toBe(true);
    expect(document.activeElement!.tagName).toBe("SELECT");
  });

  it("opens Adjust on a row set by hand that Everyday would not hold", () => {
    show({ rowGroupSize: "5000" });
    choose("row group setting");
    expect(inspector()).toBeNull();
    expect(row(adjust()!, "rowGroupSize").contains(document.activeElement)).toBe(true);
  });

  it("opens Inspect on Settings with All chosen and the row focused for any other row", () => {
    show();
    choose("row group setting");
    expect(adjust()).toBeNull();
    const panel = inspector()!;
    expect(within(panel).getByRole("tab", { name: t("settings") }).getAttribute("aria-selected")).toBe("true");
    expect(level()).toBe(t("inspectAll"));
    expect(row(panel, "rowGroupSize").contains(document.activeElement)).toBe(true);
  });

  it("focuses the row in Inspect when Inspect already covers the plan line", () => {
    show();
    fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
    fireEvent.click(within(inspector()!).getByRole("tab", { name: t("inspectFile") }));
    choose("compression setting");
    expect(adjust()).toBeNull();
    expect(within(inspector()!).getByRole("tab", { name: t("settings") }).getAttribute("aria-selected")).toBe("true");
    expect(row(inspector()!, "codec").contains(document.activeElement)).toBe(true);
  });

  it("offers no setting once no file is ready", () => {
    show();
    cleanup();
    render(<LivePanel phase={ready({ format: "docx", family: "document" })} target="html" />);
    search("setting");
    expect(screen.queryAllByRole("option").map((option) => option.textContent).join("\n")).not.toContain(t("compression"));
  });
});
