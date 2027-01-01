import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import type { Phase } from "../../state";
import { storedTheme } from "../../theme";
import { settingsControl } from "../../testing/settingsControl";
import { AppShell } from "../AppShell";
import type { SettingsControl } from "./SettingsPanel";

const appWindow = vi.hoisted(() => ({
  setTitle: vi.fn(() => Promise.resolve()),
  isMaximized: vi.fn(() => Promise.resolve(false)),
  onResized: vi.fn(() => Promise.resolve(() => {})),
}));

const invoke = vi.hoisted(() => vi.fn((_command: string): Promise<unknown> => Promise.resolve(null)));

vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => appWindow }));

const t = makeTranslator("en");
const onCancel = vi.fn();

function open(overrides: Partial<SettingsControl> = {}, phase = { name: "idle" } as Phase) {
  const view = render(
    <I18nContext.Provider value={t}>
      <AppShell
        phase={phase}
        dragging={false}
        dragPaths={[]}
        settings={settingsControl(overrides)}
        onOpen={vi.fn()}
        onOpenFolder={vi.fn()}
        onNew={vi.fn()}
      >
        <input aria-label="behind" />
        <button type="button" data-action="cancel" onClick={onCancel}>
          Stop
        </button>
      </AppShell>
    </I18nContext.Provider>,
  );
  const gear = screen.getByRole("button", { name: t("settings") });
  fireEvent.click(gear);
  return { ...view, gear };
}

const panel = () => screen.getByRole("complementary");
const page = (name: string) => fireEvent.click(within(panel()).getByRole("button", { name: new RegExp(`^${name}`) }));
const escape = (target: Element | Window = window) => fireEvent.keyDown(target, { key: "Escape", code: "Escape" });

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("Settings panel", () => {
  it("opens beside the stage as a region, marks the gear pressed and moves focus in", () => {
    const { gear, container } = open();
    expect(panel().getAttribute("aria-label")).toBe(t("settings"));
    expect(panel().getAttribute("data-region")).toBe("panel");
    expect(panel().parentElement).toBe(container.querySelector(".frame__body"));
    expect(gear.getAttribute("aria-pressed")).toBe("true");
    expect(within(panel()).getByRole("heading", { level: 2 }).textContent).toBe(t("settings"));
    expect(document.activeElement).toBe(within(panel()).getByRole("combobox", { name: t("saveTo") }));
  });

  it("says under Save to that no folder could be chosen, instead of leaving it to the stage", async () => {
    invoke.mockRejectedValue({ kind: "internal", message: "task 3 panicked", fields: { detail: "task 3 panicked" } });
    const onError = vi.fn();
    open({ onError });
    const saveTo = within(panel()).getByRole<HTMLSelectElement>("combobox", { name: t("saveTo") });
    fireEvent.change(saveTo, { target: { value: ":choose" } });
    const row = saveTo.closest<HTMLElement>(".setlead")!;
    await waitFor(() => expect(within(row).getByRole("status").textContent).toMatch(/^The folder couldn’t be chosen, so nothing changed\./));
    expect(onError).not.toHaveBeenCalled();
    fireEvent.change(saveTo, { target: { value: "" } });
    expect(within(row).getByRole("status").textContent).toBe("");
  });

  it("leaves the stage behind it usable", () => {
    const { container } = open({}, { name: "ready" } as Phase);
    expect(container.querySelector("[inert]")).toBeNull();
    expect(container.querySelector("dialog[open]")).toBeNull();
    screen.getByLabelText("behind").focus();
    expect(document.activeElement).toBe(screen.getByLabelText("behind"));
    expect(screen.getByRole("complementary")).toBeTruthy();
  });

  it("closes on Escape without stopping the work behind it and returns focus to the gear", () => {
    const { gear } = open({}, { name: "converting" } as Phase);
    escape();
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(onCancel).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(gear);
    expect(gear.getAttribute("aria-pressed")).toBe("false");
    escape();
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("closes from its Close button and from the gear, and returns focus to the gear", () => {
    const { gear } = open();
    fireEvent.click(screen.getByRole("button", { name: t("settingsClose") }));
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(document.activeElement).toBe(gear);
    fireEvent.click(gear);
    fireEvent.click(gear);
    expect(screen.queryByRole("complementary")).toBeNull();
  });

  it("closes the whole panel on Escape from a page, one layer for one press", () => {
    const { gear } = open();
    page(t("settingsKeyboard"));
    escape(document.activeElement!);
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(document.activeElement).toBe(gear);
  });

  it("moves focus into each page and back to the row it came from", () => {
    open();
    for (const [name, first] of [
      [t("settingsFileTypes"), () => screen.getByRole("switch", { name: t("settingsRemember") })],
      [t("settingsAppearance"), () => screen.getByRole("combobox", { name: t("theme") })],
      [t("startPresets"), () => screen.getByRole("button", { name: t("settingsBack") })],
      [t("settingsKeyboard"), () => within(panel()).getByRole("button", { name: new RegExp(`^${t("startOpenFiles")}`) })],
    ] as const) {
      page(name);
      expect(panel().getAttribute("aria-label")).toBe(t("settingsPage", { page: name }));
      expect(within(panel()).getByRole("heading", { level: 2 }).textContent).toBe(name);
      expect(document.activeElement).toBe(first());
      fireEvent.click(screen.getByRole("button", { name: t("settingsBack") }));
      expect(document.activeElement).toBe(within(panel()).getByRole("button", { name: new RegExp(`^${name}`) }));
    }
  });

  it("keeps the start screen live beside Settings", () => {
    const { container } = open();
    expect(container.querySelector(".stage__idle")).toBeNull();
    expect(screen.getByRole("button", { name: t("startOpenFiles") })).toBeTruthy();
    page(t("settingsAppearance"));
    expect(screen.getByRole("button", { name: t("startOpenFiles") })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: t("settingsClose") }));
    expect(screen.getByRole("button", { name: t("startOpenFiles") })).toBeTruthy();
  });

  it("draws no focus ring on its first control when a mouse opened it, until a key is pressed", () => {
    const { gear } = open();
    fireEvent.click(gear);
    fireEvent.mouseDown(gear);
    fireEvent.click(gear);
    const saveTo = screen.getByRole("combobox", { name: t("saveTo") });
    expect(document.activeElement).toBe(saveTo);
    expect(saveTo.hasAttribute("data-quiet-focus")).toBe(true);
    fireEvent.keyDown(saveTo, { key: "Shift" });
    expect(saveTo.hasAttribute("data-quiet-focus")).toBe(false);
  });

  it("holds only where results go on its first page", () => {
    open({ routes: { csv: { to: "parquet", updatedAt: 1 } } });
    expect(within(panel()).getAllByRole("combobox").map((select) => select.id)).toEqual([
      screen.getByRole("combobox", { name: t("saveTo") }).id,
      screen.getByRole("combobox", { name: t("ifExists") }).id,
    ]);
    expect(within(panel()).queryByRole("switch")).toBeNull();
    expect(within(panel()).queryByRole("table")).toBeNull();
  });

  it("holds the conversion defaults as rows that report each change", () => {
    const setRememberTargets = vi.fn();
    const setColumnTypesDefault = vi.fn();
    const setSaving = vi.fn();
    const saving = settingsControl().saving;
    open({ setRememberTargets, setColumnTypesDefault, setSaving, saving });
    fireEvent.change(screen.getByRole("combobox", { name: t("ifExists") }), { target: { value: "replace" } });
    expect(setSaving).toHaveBeenCalledExactlyOnceWith({ ...saving, ifExists: "replace" });
    page(t("settingsFileTypes"));
    fireEvent.click(screen.getByRole("switch", { name: t("settingsRemember") }));
    expect(setRememberTargets).toHaveBeenCalledExactlyOnceWith(false);
    const types = screen.getByRole("combobox", { name: t("columnTypesSetting") });
    expect(types.getAttribute("aria-describedby")).toBe(screen.getByText(t("columnTypesWhere")).id);
    fireEvent.change(types, { target: { value: "text" } });
    expect(setColumnTypesDefault).toHaveBeenCalledExactlyOnceWith("text");
  });

  it("writes the whole chosen folder under Save to, and nothing next to the original", () => {
    const folder = "C:\\Users\\dana\\Clients\\Northern region\\Quarterly reports";
    open({ saving: { ...settingsControl().saving, saveTo: folder, recentFolders: [folder] } });
    const line = within(panel()).getByText(folder);
    expect(line.getAttribute("dir")).toBe("ltr");
    expect(screen.getByRole("combobox", { name: t("saveTo") }).getAttribute("aria-describedby")).toBe(line.id);
    cleanup();
    open({ saving: { ...settingsControl().saving, saveTo: "D:\\in\u202Egpj" } });
    expect(within(panel()).getByText("D:\\in<U+202E>gpj")).toBeTruthy();
    cleanup();
    open();
    expect(screen.getByRole("combobox", { name: t("saveTo") }).hasAttribute("aria-describedby")).toBe(false);
  });

  it("hides the remembered targets while remembering is off", () => {
    open({ rememberTargets: false, routes: { csv: { to: "parquet", updatedAt: 1 } } });
    page(t("settingsFileTypes"));
    expect(screen.getByRole("switch", { name: t("settingsRemember") }).getAttribute("aria-checked")).toBe("false");
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.queryByText(t("routesEmpty"))).toBeNull();
  });

  it("lists the four categories by name, and no add-on or connection row", () => {
    open({ theme: "dark", lang: "ar" });
    const rows = within(screen.getByRole("navigation", { name: t("settingsMore") })).getAllByRole("button");
    expect(rows.map((row) => [row.getAttribute("data-nav"), row.textContent])).toEqual([
      ["files", t("settingsFileTypes")],
      ["presets", t("startPresets")],
      ["appearance", t("settingsAppearance")],
      ["keyboard", t("settingsKeyboard")],
    ]);
    expect(panel().textContent).not.toMatch(/add-on|connection|managed/i);
  });

  it("opens About and its notices as pages, each stepping back to the page before", () => {
    open();
    fireEvent.click(within(panel()).getByRole("button", { name: t("aboutTitle") }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(within(panel()).getByRole("heading", { level: 2 }).textContent).toBe(t("aboutTitle"));
    expect(document.activeElement).toBe(within(panel()).getByRole("button", { name: t("settingsBack") }));
    fireEvent.click(within(panel()).getByRole("button", { name: t("aboutNoticesOpen") }));
    expect(within(panel()).getByRole("heading", { level: 2 }).textContent).toBe(t("aboutNoticesOpen"));
    fireEvent.click(within(panel()).getByRole("button", { name: t("aboutBack") }));
    expect(document.activeElement).toBe(within(panel()).getByRole("button", { name: t("aboutNoticesOpen") }));
    fireEvent.click(within(panel()).getByRole("button", { name: t("settingsBack") }));
    expect(document.activeElement).toBe(within(panel()).getByRole("button", { name: t("aboutTitle") }));
    escape();
    expect(screen.queryByRole("complementary")).toBeNull();
  });

  it("lists the themes as Dark, Light and Match system, with Match system chosen in a fresh profile", () => {
    window.localStorage.clear();
    open({ theme: storedTheme() });
    page(t("settingsAppearance"));
    const theme = screen.getByRole("combobox", { name: t("theme") }) as HTMLSelectElement;
    expect([...theme.options].map((option) => [option.value, option.textContent])).toEqual([
      ["dark", "Dark"],
      ["light", "Light"],
      ["system", "Match system"],
    ]);
    expect(theme.selectedOptions[0].textContent).toBe("Match system");
  });

  it.each([
    ["ar", "مطابقة النظام"],
    ["es", "Igual que el sistema"],
    ["fr", "Comme le système"],
  ] as const)("says Match system in %s", (lang, text) => {
    expect(makeTranslator(lang)("themeSystem")).toBe(text);
  });

  it("reports a theme and a language chosen on the Appearance page", () => {
    const setTheme = vi.fn();
    const setLang = vi.fn();
    open({ setTheme, setLang });
    page(t("settingsAppearance"));
    fireEvent.change(screen.getByRole("combobox", { name: t("theme") }), { target: { value: "dark" } });
    fireEvent.change(screen.getByRole("combobox", { name: t("language") }), { target: { value: "fr" } });
    expect(setTheme).toHaveBeenCalledExactlyOnceWith("dark");
    expect(setLang).toHaveBeenCalledExactlyOnceWith("fr");
  });
});
