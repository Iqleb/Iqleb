import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../hooks/useI18n";
import { makeTranslator } from "../i18n";
import type { RunRow } from "../sessions/runRows";
import type { Phase } from "../state";
import { settingsControl } from "../testing/settingsControl";
import { AppShell } from "./AppShell";
import type { SettingsControl } from "./settings/SettingsPanel";

const appWindow = vi.hoisted(() => ({
  setTitle: vi.fn(() => Promise.resolve()),
  isMaximized: vi.fn(() => Promise.resolve(false)),
  onResized: vi.fn(() => Promise.resolve(() => {})),
}));

vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => appWindow }));

HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
  this.setAttribute("open", "");
};

const t = makeTranslator("en");
const onOpen = vi.fn();
const onNew = vi.fn();
const onSelect = vi.fn();
const onClear = vi.fn(() => Promise.resolve(false));
const onToggle = vi.fn();
const onChoose = vi.fn();

const run = (id: string, selected: boolean): RunRow => ({
  id,
  name: `${id}.csv`,
  to: "parquet",
  status: "done",
  failures: false,
  at: 0,
  selected,
  conversionId: id,
  entry: null,
});
const rows = [run("orders", true), run("clients", false)];

function renderShell(phase: string, overrides: Partial<SettingsControl> = {}, withRuns = true, now = 0) {
  return render(
    <I18nContext.Provider value={t}>
      <AppShell
        phase={{ name: phase, path: "/data/orders.csv" } as Phase}
        dragging={false}
        target="parquet"
        settings={settingsControl(overrides)}
        onOpen={onOpen}
        onOpenFolder={vi.fn()}
        onNew={onNew}
        runs={withRuns ? { rows, openId: "open", now, open: false, onToggle, onSelect, onClear } : undefined}
        formats={phase === "ready" ? { offered: ["parquet", "json", "xlsx"], onChoose } : null}
      >
        <button type="button">In the stage</button>
      </AppShell>
    </I18nContext.Provider>,
  );
}

const ctrlK = () => fireEvent.keyDown(window, { key: "k", code: "KeyK", ctrlKey: true });
const palette = () => screen.queryByRole("dialog", { name: t("search") });
const input = () => screen.getByRole("combobox") as HTMLInputElement;
const type = (value: string) => fireEvent.change(input(), { target: { value } });
const key = (name: string) => fireEvent.keyDown(input(), { key: name, code: name });
const groups = () => within(screen.getByRole("listbox")).getAllByRole("group").map((group) => group.getAttribute("aria-label"));
const labels = (group: string) =>
  within(within(screen.getByRole("listbox")).getByRole("group", { name: group }))
    .getAllByRole("option")
    .map((option) => option.querySelector("bdi")!.textContent);

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("search from the top bar", () => {
  it("opens with its key, from the field and from the icon, and gives focus back on Esc", () => {
    renderShell("ready");
    const stage = screen.getByRole("button", { name: "In the stage" });
    stage.focus();
    ctrlK();
    expect(palette()).toBeTruthy();
    expect(document.activeElement).toBe(input());
    key("Escape");
    expect(palette()).toBeNull();
    expect(document.activeElement).toBe(stage);
    for (const button of screen.getAllByRole("button", { name: t("searchPlaceholder") })) {
      fireEvent.click(button);
      expect(palette()).toBeTruthy();
      key("Escape");
      expect(palette()).toBeNull();
    }
  });

  it("lists Files, Formats, Commands and Options in that order", () => {
    renderShell("ready");
    ctrlK();
    expect(groups()).toEqual([t("paletteFiles"), t("paletteFormats"), t("paletteCommands"), t("paletteOptions")]);
    expect(labels(t("paletteFiles"))).toEqual(["clients.csv"]);
    expect(labels(t("paletteFormats"))).toEqual(["Convert to JSON", "Convert to XLSX"]);
    expect(labels(t("paletteOptions"))).toEqual([
      t("theme"),
      t("language"),
      t("settingsRemember"),
      t("columnTypesSetting"),
      t("ifExists"),
    ]);
  });

  it("names the day of a file as of now", () => {
    renderShell("ready", {}, true, 86_400_000);
    ctrlK();
    expect(palette()!.querySelector('[data-item="file-clients"] .palette__hint')!.textContent).toMatch(/^Yesterday /);
  });

  it("says what commands and options apply to, only while the open file waits for Convert", () => {
    renderShell("ready");
    ctrlK();
    expect(within(palette()!).getByText(t("paletteApplies"))).toBeTruthy();
    cleanup();
    for (const phase of ["idle", "converting"]) {
      renderShell(phase);
      ctrlK();
      expect(within(palette()!).queryByText(t("paletteApplies"))).toBeNull();
      cleanup();
    }
  });

  it("shows another conversion and picks a target, each by keyboard alone", () => {
    renderShell("ready");
    ctrlK();
    key("Enter");
    expect(onSelect).toHaveBeenCalledWith(rows[1]);
    expect(palette()).toBeNull();
    ctrlK();
    type("json");
    key("Enter");
    expect(onChoose).toHaveBeenCalledWith("json");
    expect(palette()).toBeNull();
  });

  it("runs a command: a page of Settings, Help on a tab, New conversion", () => {
    renderShell("ready");
    ctrlK();
    type(t("settingsKeyboard"));
    key("Enter");
    expect(screen.getByRole("complementary", { name: t("settingsPage", { page: t("settingsKeyboard") }) })).toBeTruthy();
    ctrlK();
    type(t("startFormats"));
    key("Enter");
    expect(screen.getByRole("tab", { name: t("helpTabFormats") }).getAttribute("aria-selected")).toBe("true");
    ctrlK();
    type(t("aboutTitle"));
    key("Enter");
    expect(screen.getByRole("heading", { level: 2, name: t("aboutTitle") })).toBeTruthy();
    ctrlK();
    type(t("newConversion"));
    key("Enter");
    expect(onNew).toHaveBeenCalledOnce();
  });

  it("clears the conversions list and shows or hides it", () => {
    renderShell("ready");
    ctrlK();
    type(t("clearConversions"));
    expect(labels(t("paletteCommands"))).toEqual([t("clearConversions")]);
    key("Enter");
    expect(onClear).toHaveBeenCalledOnce();
    ctrlK();
    type(t("paletteShowConversions"));
    key("Enter");
    expect(onToggle).toHaveBeenCalledOnce();
  });

  it("offers nothing about a list that is empty", () => {
    renderShell("idle", {}, false);
    ctrlK();
    expect(groups()).toEqual([t("paletteCommands"), t("paletteOptions")]);
    expect(labels(t("paletteCommands"))).not.toContain(t("clearConversions"));
    expect(labels(t("paletteCommands"))).not.toContain(t("paletteShowConversions"));
    expect(labels(t("paletteCommands"))).not.toContain(t("newConversion"));
    expect(labels(t("paletteCommands"))).toContain(t("startOpenFiles"));
  });

  it("offers no way to open a file while work is running", () => {
    renderShell("converting");
    ctrlK();
    expect(labels(t("paletteCommands"))).not.toContain(t("startOpenFiles"));
    expect(labels(t("paletteCommands"))).not.toContain(t("startOpenFolder"));
  });

  it("changes an option's value in place, and Esc steps back one level before it closes", () => {
    const setTheme = vi.fn();
    const setRememberTargets = vi.fn();
    renderShell("ready", { setTheme, setRememberTargets });
    ctrlK();
    type(t("theme"));
    key("Enter");
    expect(screen.getByRole("listbox", { name: t("paletteValues", { option: t("theme") }) })).toBeTruthy();
    key("Escape");
    expect(palette()).toBeTruthy();
    expect(screen.getByRole("listbox", { name: t("paletteResults") })).toBeTruthy();
    key("Enter");
    key("ArrowUp");
    key("ArrowUp");
    key("Enter");
    expect(setTheme).toHaveBeenCalledWith("dark");
    expect(palette()).toBeTruthy();
    expect(within(palette()!).getByRole("status").textContent).toBe(
      t("paletteChanged", { option: t("theme"), value: t("themeDark") }),
    );
    expect(screen.queryByRole("complementary")).toBeNull();
    type(t("settingsRemember"));
    key("Enter");
    key("ArrowDown");
    key("Enter");
    expect(setRememberTargets).toHaveBeenCalledWith(false);
    key("Escape");
    expect(palette()).toBeNull();
  });

  it("keeps the app's keys quiet while the search is open", () => {
    renderShell("ready");
    ctrlK();
    fireEvent.keyDown(window, { key: "o", code: "KeyO", ctrlKey: true });
    fireEvent.keyDown(window, { key: "F1", code: "F1" });
    expect(onOpen).not.toHaveBeenCalled();
    expect(screen.queryByRole("complementary")).toBeNull();
  });
});
