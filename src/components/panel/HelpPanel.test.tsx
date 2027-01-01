import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TARGETS, formatShortName } from "../../formats";
import { I18nContext } from "../../hooks/useI18n";
import { LANGS, makeTranslator, type Lang } from "../../i18n";
import { applyLang } from "../../language";
import { HELP_TABS, HelpPanel, formatRows, type HelpTab } from "./HelpPanel";

const t = makeTranslator("en");
const ar = makeTranslator("ar");
const on = { onClose: vi.fn(), onSearch: vi.fn(), onTerminal: vi.fn(), onSettings: vi.fn() };

function Host({ lang = "en", start = "start" }: { lang?: Lang; start?: HelpTab }) {
  const [tab, setTab] = useState<HelpTab>(start);
  return (
    <I18nContext.Provider value={makeTranslator(lang)}>
      <HelpPanel tab={tab} onTab={setTab} {...on} />
    </I18nContext.Provider>
  );
}

const tabs = () => screen.getAllByRole("tab");
const selected = () => tabs().find((tab) => tab.getAttribute("aria-selected") === "true")!;
const shown = () => screen.getByRole("tabpanel").getAttribute("data-help");
const press = (key: string) => fireEvent.keyDown(document.activeElement!, { key, code: key });

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  applyLang("en");
});

describe("Help panel", () => {
  it("is an end panel with three tabs, Start first, and focus on the chosen tab", () => {
    render(<Host />);
    const panel = screen.getByRole("complementary", { name: t("helpTitle") });
    expect(within(panel).getByRole("heading", { level: 2 }).textContent).toBe(t("helpTitle"));
    expect(screen.getByRole("tablist", { name: t("helpTopics") })).toBeTruthy();
    expect(tabs().map((tab) => tab.textContent)).toEqual(["Start", "Command line", "Formats"]);
    expect(tabs().map((tab) => tab.tabIndex)).toEqual([0, -1, -1]);
    expect(document.activeElement).toBe(selected());
    expect(screen.getByRole("tabpanel").getAttribute("aria-labelledby")).toBe(selected().id);
    expect(selected().getAttribute("aria-controls")).toBe(screen.getByRole("tabpanel").id);
    expect(shown()).toBe("start");
    expect(within(panel).getByRole("heading", { level: 3 }).textContent).toBe("What Iqleb never does");
  });

  it("leads through a conversion in three numbered steps", () => {
    render(<Host />);
    const list = screen.getByRole("list");
    expect(list.tagName).toBe("OL");
    const steps = within(list).getAllByRole("listitem");
    expect(steps.map((step) => step.querySelector("strong")!.textContent)).toEqual(["Drop or open files or a folder.", "Check what Iqleb found.", "Convert."]);
    expect(steps[2].textContent).toBe("Convert. By default, each result is saved next to its original, which never changes.");
  });

  it("opens the search, the shortcuts, the terminal and About from a row each", () => {
    render(<Host />);
    const rows = within(screen.getByRole("navigation", { name: "Where things are" })).getAllByRole("button");
    expect(rows.map((row) => row.textContent)).toEqual(
      ([["helpSearchTitle", "helpSearchBody"], ["helpKeysTitle", "helpKeysBody"], ["terminal", "helpTerminalBody"], ["aboutTitle", "helpAboutBody"]] as const).map(
        ([title, body]) => t(title) + t(body),
      ),
    );
    for (const row of rows) fireEvent.click(row);
    expect(on.onSearch).toHaveBeenCalledOnce();
    expect(on.onTerminal).toHaveBeenCalledOnce();
    expect(on.onSettings.mock.calls).toEqual([["keyboard"], ["about"]]);
    expect(on.onClose).not.toHaveBeenCalled();
  });

  it("breaks the line of what Iqleb never does only between two of its items", () => {
    render(<Host />);
    const line = screen.getByRole("heading", { level: 3 }).nextElementSibling!.textContent!;
    expect(line.split(" ").map((item) => item.replaceAll("\u00a0", " "))).toEqual([
      "Edit your data ·",
      "upload your files ·",
      "send usage data ·",
      "update itself ·",
      "read text out of images",
    ]);
  });

  it("prints no key anywhere and points to the Keyboard page", () => {
    render(<Host />);
    for (const tab of tabs()) {
      fireEvent.click(tab);
      expect(screen.getByRole("complementary").querySelector("kbd, .keycap")).toBeNull();
      expect(screen.getByRole("complementary").textContent).not.toMatch(/Ctrl|F1|Esc\b/);
    }
    fireEvent.click(tabs()[0]);
    expect(screen.getByText(t("helpKeysBody"))).toBeTruthy();
  });

  it("turns the arrow keys round in Arabic", () => {
    applyLang("ar");
    render(<Host lang="ar" />);
    expect(tabs().map((tab) => tab.textContent)).toEqual([ar("helpTabStart"), ar("helpTabCli"), ar("helpTabFormats")]);
    press("ArrowLeft");
    expect(shown()).toBe("cli");
    expect(document.activeElement).toBe(selected());
    press("ArrowRight");
    expect(shown()).toBe("start");
    press("ArrowRight");
    expect(shown()).toBe("formats");
    press("Home");
    expect(shown()).toBe("start");
    press("End");
    expect(shown()).toBe("formats");
  });

  it("keeps one tab stop among the tabs, on the one that is open", () => {
    render(<Host start="cli" />);
    expect(tabs().map((tab) => tab.tabIndex)).toEqual([-1, 0, -1]);
    press("ArrowRight");
    expect(tabs().map((tab) => tab.tabIndex)).toEqual([-1, -1, 0]);
    expect(document.activeElement).toBe(selected());
  });

  it.each(LANGS.map(({ code }) => code))("says what the arrow keys do, in words, in %s", (lang) => {
    render(<Host lang={lang} />);
    const said = makeTranslator(lang);
    expect(document.body.textContent).toContain(said("helpKeysBody"));
    expect(said("helpKeysBody").toLowerCase()).toContain(said("helpKeysArrows").toLowerCase());
    expect(t("helpKeysBody")).toContain("arrow keys move between tabs and view options");
  });

  it.each(HELP_TABS)("lets the keyboard reach and scroll the text of the %s tab; only Start holds controls, its four rows", (tab) => {
    render(<Host start={tab} />);
    const body = screen.getByRole("tabpanel");
    expect(body.querySelectorAll("button, input, select, a[href]")).toHaveLength(tab === "start" ? 4 : 0);
    expect(body.tabIndex).toBe(0);
    expect(document.activeElement).toBe(selected());
  });

  it("shows the two terminal commands and where the tool ships", () => {
    render(<Host start="cli" />);
    expect([...document.querySelectorAll(".help__command")].map((command) => command.textContent)).toEqual([
      "iqleb convert orders.csv --to parquet",
      "iqleb inspect orders.csv",
    ]);
    expect(screen.getByText(/iqleb-cli-x64\.exe/)).toBeTruthy();
  });

  it("lists every format that converts, straight from the generated tables", () => {
    render(<Host start="formats" />);
    const sources = Object.keys(TARGETS);
    const rows = [...document.querySelectorAll<HTMLElement>("tr[data-format]")];
    expect(rows.map((row) => row.dataset.format).sort()).toEqual([...sources].sort());
    expect(rows.length).toBeGreaterThan(10);
    for (const row of rows) {
      const format = row.dataset.format!;
      expect(row.querySelector("th")!.textContent).toBe(formatShortName(format, t));
      const names = TARGETS[format].map((target) => formatShortName(target, t));
      expect(names.length).toBeGreaterThan(0);
      expect(new Set(names).size).toBe(names.length);
      expect([...row.querySelectorAll("td bdi")].map((name) => name.textContent)).toEqual(names);
    }
    expect(formatRows(t).map((row) => row.from)).toEqual(
      formatRows(t)
        .map((row) => row.from)
        .sort((a, b) => a.localeCompare(b, "en")),
    );
    expect(screen.getAllByRole("columnheader").map((head) => head.textContent)).toEqual([t("routesFrom"), t("routesTo")]);
  });

  it("closes from its own button", () => {
    render(<Host />);
    fireEvent.click(screen.getByRole("button", { name: t("helpClose") }));
    expect(on.onClose).toHaveBeenCalledOnce();
  });
});
