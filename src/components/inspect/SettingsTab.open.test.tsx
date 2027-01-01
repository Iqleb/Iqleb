import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { makeTranslator } from "../../i18n";
import { InspectShell } from "../../testing/inspectShell";
import { LivePanel, chooseLevel, inspector, openAllSettings, ready, settingRows } from "../../testing/settingsTab";
import { PHASES, filePanel } from "../../testing/stagePanels";

afterEach(cleanup);

const t = makeTranslator("en");
const button = () => screen.getByRole("button", { name: t("inspect") });
const tab = (name: string) => within(inspector()!).getByRole("tab", { name });
const level = () => within(inspector()!).getByRole("radio", { checked: true }).textContent;
const adjust = () => document.querySelector<HTMLElement>(".adjust[role=dialog]");
const loose = { format: "csv", looksNonTabular: true } as const;

describe("opening the Settings tab", () => {
  it("opens from All settings in Inspect, which closes Adjust first", () => {
    render(<LivePanel phase={ready({ format: "csv" })} />);
    fireEvent.click(document.querySelector<HTMLElement>("button.planline")!);
    const all = within(adjust()!).getByRole("button", { name: t("adjustAllSettings") });
    fireEvent.click(all);
    expect(adjust()).toBeNull();
    expect(tab(t("settings")).getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(tab(t("settings")));
    expect(button().getAttribute("aria-pressed")).toBe("true");
  });

  it("comes back to Settings from All settings in Inspect after another tab was shown", () => {
    render(<LivePanel phase={ready({ format: "csv" })} />);
    fireEvent.click(button());
    fireEvent.click(tab(t("inspectFile")));
    fireEvent.click(button());
    fireEvent.click(document.querySelector<HTMLElement>("button.planline")!);
    fireEvent.click(within(adjust()!).getByRole("button", { name: t("adjustAllSettings") }));
    expect(tab(t("settings")).getAttribute("aria-selected")).toBe("true");
  });

  it("leaves no All settings disclosure and no settings on the stage", () => {
    render(<LivePanel phase={ready({ format: "csv" })} />);
    expect(document.querySelector("details.allsettings")).toBeNull();
    expect(document.querySelector(".filestage details")).toBeNull();
    expect(screen.queryByText("All settings")).toBeNull();
    expect(document.querySelector(".filestage [data-setting]")).toBeNull();
  });

  it("opens by itself for a file that may not be a table, with the separator in view and focus left alone", () => {
    const shown = vi.fn();
    Element.prototype.scrollIntoView = shown;
    render(<LivePanel phase={ready(loose)} />);
    Reflect.deleteProperty(Element.prototype, "scrollIntoView");
    expect(inspector()).toBeTruthy();
    expect(tab(t("settings")).getAttribute("aria-selected")).toBe("true");
    const separator = settingRows().find((row) => row.dataset.setting === "separator")!;
    expect(separator.hidden).toBe(false);
    const group = separator.closest<HTMLElement>("[data-group]")!;
    expect(group.dataset.group).toBe("input");
    expect(shown.mock.calls[shown.mock.contexts.indexOf(group.querySelector("h3"))]).toEqual([{ block: "nearest" }]);
    expect(within(separator).getByLabelText(t("delimiter"))).toBeTruthy();
    expect(inspector()!.contains(document.activeElement)).toBe(false);
  });

  it("stays closed once it is closed for that file", () => {
    const view = render(<LivePanel phase={ready(loose)} />);
    fireEvent.click(button());
    expect(inspector()).toBeNull();
    view.rerender(<LivePanel phase={ready(loose)} />);
    expect(inspector()).toBeNull();
  });

  it("follows the lifted choice over what the file looks like", () => {
    render(<LivePanel phase={ready({ format: "csv" })} over={{ textOptionsOpen: true }} />);
    expect(inspector()).toBeTruthy();
    cleanup();
    render(<LivePanel phase={ready(loose)} over={{ textOptionsOpen: false }} />);
    expect(inspector()).toBeNull();
  });

  it("starts on Settings and Everyday each time a file opens", () => {
    const view = render(<LivePanel phase={ready({ format: "csv" })} />);
    openAllSettings();
    fireEvent.click(tab(t("inspectFile")));
    view.rerender(<LivePanel phase={ready({ format: "csv" }, "C:/data/other.csv")} />);
    expect(inspector()).toBeNull();
    fireEvent.click(button());
    expect(tab(t("settings")).getAttribute("aria-selected")).toBe("true");
    expect(level()).toBe(t("inspectEveryday"));
  });

  it("keeps All while the same file stays open", () => {
    render(<LivePanel phase={ready({ format: "csv" })} />);
    openAllSettings();
    fireEvent.click(button());
    fireEvent.click(button());
    expect(level()).toBe(t("inspectAll"));
    chooseLevel("everyday");
    expect(level()).toBe(t("inspectEveryday"));
  });

  it.each(["converting", "done"] as const)("holds no Settings tab while %s", (name) => {
    render(<InspectShell phase={PHASES[name]}>{filePanel(PHASES[name])}</InspectShell>);
    fireEvent.click(button());
    const tabs = within(inspector()!).getAllByRole("tab");
    expect(tabs.map((item) => item.id.split("-").pop())).toEqual(["changes", "file"]);
    expect(tabs[0].getAttribute("aria-selected")).toBe("true");
  });
});
