import { describe, expect, it, vi } from "vitest";
import { makeTranslator } from "../../i18n";
import { runRows, type RunRow } from "../../sessions/runRows";
import { historyEntry } from "../../testing/sessionFixtures";
import { settingsControl } from "../../testing/settingsControl";
import { PALETTE_GROUPS, matchItems, paletteItems, type PaletteItem } from "./items";
import { paletteSource } from "../../testing/paletteSource";

const t = makeTranslator("en");

const row = (id: string, selected = false): RunRow => ({
  id,
  name: `${id}.csv`,
  to: "parquet",
  status: "done",
  failures: false,
  at: 1,
  selected,
  conversionId: id,
  entry: null,
});

const labels = (items: PaletteItem[], group: string) => items.filter((item) => item.group === group).map((item) => item.label);
const run = (items: PaletteItem[], id: string) => {
  const item = items.find((entry) => entry.id === id);
  if (!item || !("run" in item)) throw new Error(id);
  item.run();
};

describe("palette items", () => {
  it("orders the groups Files, Formats, Commands, Options", () => {
    expect(PALETTE_GROUPS.map(([group]) => group)).toEqual(["files", "formats", "commands", "options"]);
    expect(PALETTE_GROUPS.map(([, key]) => t(key))).toEqual(["Files", "Formats", "Commands", "Options"]);
  });

  it("lists the other conversions as files and opens the one chosen", () => {
    const onSelect = vi.fn();
    const rows = [row("a", true), row("b")];
    const items = paletteItems(t, paletteSource({ rows, onSelect }));
    expect(labels(items, "files")).toEqual(["b.csv"]);
    run(items, "file-b");
    expect(onSelect).toHaveBeenCalledWith(rows[1]);
  });

  it("says how many files of a run were converted when some failed", () => {
    const entry = historyEntry({ status: "failed", inputCount: 42, outputCount: 41, failedCount: 1 });
    const items = paletteItems(t, paletteSource({ rows: runRows([], "", [entry], "csv") }));
    expect(items.find((item) => item.group === "files")?.hint).toMatch(/ · 41 of 42 converted$/);
  });

  it("offers every other target of the open file and sets the one chosen", () => {
    const onChoose = vi.fn();
    const items = paletteItems(t, paletteSource({ formats: { offered: ["parquet", "json", "xlsx"], current: "parquet", onChoose } }));
    expect(labels(items, "formats")).toEqual(["Convert to JSON", "Convert to XLSX"]);
    run(items, "format-json");
    expect(onChoose).toHaveBeenCalledWith("json");
    expect(labels(paletteItems(t, paletteSource()), "formats")).toEqual([]);
  });

  it("offers only the commands that can run now", () => {
    const idle = labels(paletteItems(t, paletteSource()), "commands");
    expect(idle).toEqual([
      "Open files",
      "Open a folder",
      "Settings",
      "File types",
      "Appearance and language",
      "Presets",
      "Keyboard",
      "Help",
      "Supported formats",
      "About Iqleb",
    ]);
    const busy = labels(paletteItems(t, paletteSource({ busy: true, idle: false })), "commands");
    expect(busy).not.toContain("Open files");
    expect(busy).not.toContain("Open a folder");
    expect(busy).toContain("New conversion");
  });

  it("offers Inspect, or Close Inspect while it is open, as a command of the open file", () => {
    const toggle = vi.fn();
    const closed = paletteItems(t, paletteSource({ idle: false, inspect: { open: false, toggle } }));
    expect(labels(closed, "commands")).toContain("Inspect");
    expect(labels(closed, "commands")).not.toContain("Close Inspect");
    expect(closed.find((item) => item.id === "command-inspect")?.group).toBe("commands");
    run(closed, "command-inspect");
    expect(toggle).toHaveBeenCalledTimes(1);
    const open = paletteItems(t, paletteSource({ idle: false, inspect: { open: true, toggle } }));
    expect(labels(open, "commands")).toContain("Close Inspect");
    expect(labels(open, "commands")).not.toContain("Inspect");
    expect(paletteItems(t, paletteSource()).some((item) => item.id === "command-inspect")).toBe(false);
  });

  it("runs each command through the handler it was given", () => {
    const given = paletteSource({ idle: false, list: { open: true, onToggle: vi.fn(), onClear: vi.fn() } });
    const items = paletteItems(t, given);
    run(items, "command-open");
    run(items, "command-open-folder");
    run(items, "command-new");
    run(items, "command-conversions");
    run(items, "command-clear-conversions");
    expect(given.onOpen).toHaveBeenCalledOnce();
    expect(given.onOpenFolder).toHaveBeenCalledOnce();
    expect(given.onNew).toHaveBeenCalledOnce();
    expect(given.list?.onToggle).toHaveBeenCalledOnce();
    expect(given.list?.onClear).toHaveBeenCalledOnce();
    for (const page of ["settings", "appearance", "presets", "keyboard", "about"]) run(items, `command-${page}`);
    expect(vi.mocked(given.onSettings).mock.calls.map(([page]) => page)).toEqual(["root", "appearance", "presets", "keyboard", "about"]);
    run(items, "command-help");
    run(items, "command-formats");
    expect(vi.mocked(given.onHelp).mock.calls.map(([tab]) => tab)).toEqual(["start", "formats"]);
  });

  it("clears the conversions list only while it has a row, and names the list by its state", () => {
    expect(labels(paletteItems(t, paletteSource()), "commands")).not.toContain("Clear the conversions list");
    const list = { open: false, onToggle: vi.fn(), onClear: vi.fn() };
    const shown = labels(paletteItems(t, paletteSource({ list })), "commands");
    expect(shown).toContain("Clear the conversions list");
    expect(shown).toContain("Show the conversions list");
    expect(labels(paletteItems(t, paletteSource({ list: { ...list, open: true } })), "commands")).toContain("Hide the conversions list");
  });

  it("shows each option with its current value and reports the value chosen", () => {
    const setTheme = vi.fn();
    const setLang = vi.fn();
    const setRememberTargets = vi.fn();
    const setColumnTypesDefault = vi.fn();
    const setSaving = vi.fn();
    const settings = settingsControl({ theme: "dark", setTheme, setLang, setRememberTargets, setColumnTypesDefault, setSaving });
    const items = paletteItems(t, paletteSource({ settings }));
    const options = items.filter((item) => item.group === "options");
    expect(options.map((item) => [item.label, item.hint])).toEqual([
      ["Theme", "Dark"],
      ["Language", "English"],
      ["Remember the target for each kind of file", "On"],
      ["Column types", "Depends on the target"],
      ["If it exists", "Add a number"],
    ]);
    const choose = (id: string, value: string) => {
      const item = options.find((entry) => entry.id === id);
      if (!item || !("onValue" in item)) throw new Error(id);
      expect(item.values.map((entry) => entry.value)).toContain(value);
      item.onValue(value);
    };
    choose("option-theme", "light");
    choose("option-language", "ar");
    choose("option-remember", "off");
    choose("option-column-types", "text");
    choose("option-if-exists", "replace");
    expect(setTheme).toHaveBeenCalledWith("light");
    expect(setLang).toHaveBeenCalledWith("ar");
    expect(setRememberTargets).toHaveBeenCalledWith(false);
    expect(setColumnTypesDefault).toHaveBeenCalledWith("text");
    expect(setSaving).toHaveBeenCalledWith({ ...settings.saving, ifExists: "replace" });
    choose("option-remember", "on");
    choose("option-if-exists", "number");
    expect(setRememberTargets).toHaveBeenLastCalledWith(true);
    expect(setSaving).toHaveBeenLastCalledWith({ ...settings.saving, ifExists: "number" });
  });

  it("offers the themes as Dark, Light and Match system, like the Appearance page", () => {
    const theme = paletteItems(t, paletteSource({ settings: settingsControl({ theme: "system" }) })).find((item) => item.id === "option-theme");
    if (!theme || !("values" in theme)) throw new Error("option-theme");
    expect(theme.hint).toBe("Match system");
    expect(theme.values).toEqual([
      { value: "dark", label: "Dark" },
      { value: "light", label: "Light" },
      { value: "system", label: "Match system" },
    ]);
  });

  it("matches every typed word in the label or the hint, in any case", () => {
    const items = [
      { label: "Open files" },
      { label: "Theme", hint: "Dark" },
      { label: "Open a folder" },
    ];
    expect(matchItems(items, "")).toEqual(items);
    expect(matchItems(items, "  OPEN  ").map((item) => item.label)).toEqual(["Open files", "Open a folder"]);
    expect(matchItems(items, "folder open").map((item) => item.label)).toEqual(["Open a folder"]);
    expect(matchItems(items, "dark").map((item) => item.label)).toEqual(["Theme"]);
    expect(matchItems(items, "open dark")).toEqual([]);
  });

  it("offers the Finder menu switch only where there is a menu, and reports a change that failed", async () => {
    const isFinderMenu = (item: PaletteItem) => item.id === "option-finder-menu";
    expect(paletteItems(t, paletteSource()).some(isFinderMenu)).toBe(false);
    const failure = { kind: "app-file-failed", message: "denied", fields: {} };
    const setFinderMenu = vi.fn().mockRejectedValue(failure);
    const onError = vi.fn();
    const settings = settingsControl({ finderMenu: { enabled: false, state: "absent" }, setFinderMenu, onError });
    const item = paletteItems(t, paletteSource({ settings })).find(isFinderMenu);
    expect(item).toMatchObject({ group: "options", label: t("finderMenu"), value: "off", hint: t("settingOff") });
    expect(matchItems([item!], "finder convert with iqleb")).toHaveLength(1);
    if (!item || !("onValue" in item)) throw new Error("no option");
    item.onValue("on");
    await Promise.resolve();
    expect(setFinderMenu).toHaveBeenCalledExactlyOnceWith(true);
    await vi.waitFor(() => expect(onError).toHaveBeenCalledExactlyOnceWith(failure));
  });
});
