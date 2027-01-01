import { act, cleanup, fireEvent, render } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(null) }));

import { I18nContext } from "../hooks/useI18n";
import { makeTranslator, type Translator } from "../i18n";
import { DEFAULT_SAVING } from "../saving";
import { folderPlan, handlers, ok, ready, running } from "../testing/folderPlan";
import { inspection } from "../testing/inspection";
import { DoneFace } from "./bar/ActionBar";
import { NoticeToken } from "./bar/NoticeToken";
import { SavingGroup } from "./bar/SavingGroup";
import { StatusLine } from "./shell/StatusLine";
import { TopBar } from "./shell/TopBar";
import { FanoutRun } from "./stage/FanoutRun";

const FOLDER = "/data/clients/northern-region/2026/final";
const saving = { ...DEFAULT_SAVING, saveTo: FOLDER, recentFolders: [FOLDER] };
const none = () => {};

const done = (folder: string) => <DoneFace title="Converted" outputPath={`${folder}/orders.parquet`} elapsedMs={5000} onReset={none} onError={none} />;

type Site = { site: string; cut: string; whole: string; node: ReactNode };

const sites = (t: Translator): Site[] => [
  { site: "the folder of a finished conversion", cut: ".bar__path", whole: FOLDER, node: done(FOLDER) },
  {
    site: "the folder of a finished workbook",
    cut: ".bar__path",
    whole: FOLDER,
    node: (
      <FanoutRun
        phase={{
          name: "sheets",
          to: "csv",
          path: "/d/book.xlsx",
          info: inspection({ format: "xlsx", sheetNames: ["S1"], fileBytes: 2048 }),
          sheets: ["S1"],
          saveTo: null,
          finished: true,
          results: [{ index: 0, input: "S1", ok: true, outputPath: `${FOLDER}/S1.csv` }],
          operationId: "op",
          cancelRequested: false,
        }}
        onCancel={none}
        onReset={none}
        onError={none}
      />
    ),
  },
  {
    site: "the folder of a finished folder plan",
    cut: ".bar__path",
    whole: FOLDER,
    node: folderPlan({ ...running(ready(), [ok("/d/shoot/a.csv")], true), savedTo: FOLDER }, handlers()),
  },
  { site: "where a finished plan was saved", cut: ".plan__saved", whole: t("planSavedNext"), node: folderPlan(running(ready(), [ok("/d/shoot/a.csv")], true), handlers()) },
  {
    site: "the folder a file will be saved in",
    cut: ".adjust__path > span",
    whole: `${FOLDER}/orders.parquet`,
    node: <SavingGroup saving={saving} planned={{ path: `${FOLDER}/orders.parquet`, replaces: false, renamed: false }} onChange={none} />,
  },
  {
    site: "the first notice",
    cut: ".ntoken__title",
    whole: "Read with semicolons as the separator",
    node: <NoticeToken notices={[{ id: "a", title: "Read with semicolons as the separator", body: "Change it in Text options.", tone: "note" }]} />,
  },
  {
    site: "a notice that has no sentence",
    cut: ".ntoken__title",
    whole: "Table alignment left out",
    node: <NoticeToken notices={[{ id: "a", title: "Table alignment left out", tone: "note" }]} />,
  },
  {
    site: "the search field",
    cut: ".topbar__search > span:last-child",
    whole: t("searchPlaceholder"),
    node: (
      <TopBar
        maximized={false}
        onStart={none}
        onNew={none}
        onSearch={none}
        help={{ open: false, onToggle: none }}
        settings={{ open: false, onToggle: none }}
      />
    ),
  },
  {
    site: "the refused file in the status line",
    cut: ".status__item[data-status]",
    whole: t("statusCantConvert", { name: "scans-of-the-northern-region.heic" }),
    node: <StatusLine word="failed" refused={t("statusCantConvert", { name: "scans-of-the-northern-region.heic" })} onAbout={none} />,
  },
];

const tip = () => document.querySelector(".tooltip")?.textContent ?? "";

function show({ cut, node }: Site, t: Translator, narrow: boolean) {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(100);
  vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockImplementation(function (this: HTMLElement) {
    return narrow && this.matches(cut) ? 150 : 100;
  });
  render(<I18nContext.Provider value={t}>{node}</I18nContext.Provider>);
  return document.querySelector<HTMLElement>(cut)!;
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe.each(["en", "ar"] as const)("text cut for want of room in %s", (lang) => {
  const t = makeTranslator(lang);

  it.each(sites(t))("shows $site whole on hover", (site) => {
    fireEvent.mouseEnter(show(site, t, true));
    act(() => void vi.advanceTimersByTime(300));
    expect(tip()).toContain(site.whole);
  });

  it.each(sites(t))("shows $site whole on keyboard focus", (site) => {
    const stop = show(site, t, true).closest<HTMLElement>("button, [tabindex='0']")!;
    expect(stop).not.toBeNull();
    const matches = stop.matches.bind(stop);
    vi.spyOn(stop, "matches").mockImplementation((selector) => selector === ":focus-visible" || matches(selector));
    act(() => stop.focus());
    act(() => void vi.advanceTimersByTime(10));
    expect(tip()).toContain(site.whole);
  });

  it.each(sites(t))("gives $site no title, and no tab stop while it fits", (site) => {
    const text = show(site, t, false);
    expect(text.closest("[title]")).toBeNull();
    expect(text.closest("[tabindex='0']")).toBeNull();
  });
});

it("shows a folder that is shortened in words whole, even where the short form fits", () => {
  const folder = `${FOLDER}/quarterly-reports/signed-and-sent`;
  const text = show({ site: "", cut: ".bar__path", whole: folder, node: done(folder) }, makeTranslator("en"), false);
  expect(text.textContent).toBe("…/2026/final/quarterly-reports/signed-and-sent");
  expect(text.tabIndex).toBe(0);
  fireEvent.mouseEnter(text);
  act(() => void vi.advanceTimersByTime(300));
  expect(tip()).toBe(folder);
});
