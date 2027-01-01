import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { formatShortName, targetsFor } from "../../formats";
import { makeTranslator, type Lang } from "../../i18n";
import type { DesktopInspection } from "../../ipc.generated";
import { SETTING_GROUPS, isDrawn, routeSettings, setByHand, type SettingValues } from "../../settingsRegistry";
import { defaults, inspection, picture, streams } from "../../testing/inspection";
import { LivePanel, chooseLevel, inspector, openAllSettings, ready, settingRows } from "../../testing/settingsTab";

afterEach(cleanup);

const slides = { slides: 3, hiddenSlides: [], unsupported: [] } as unknown as DesktopInspection["presentation"];
const hand: Partial<SettingValues> = {
  codec: "zstd",
  image: { ...defaults().image, lossless: true },
  pdf: { ...defaults().pdf, orientation: "landscape" },
  audio: { ...defaults().audio, sampleRate: 22_050 },
  dialect: { ...defaults().dialect, quote: "'" },
};

const ROUTES: [string, Partial<DesktopInspection>, string, Partial<SettingValues>][] = [
  ["CSV to Parquet", { format: "csv" }, "parquet", {}],
  ["CSV to Parquet with settings set by hand", { format: "csv" }, "parquet", hand],
  ["fixed-width text to Parquet", { format: "fwf" }, "parquet", {}],
  ["a workbook to CSV", { format: "xlsx", sheetNames: ["First", "Second"] }, "csv", {}],
  ["a workbook to PDF", { format: "xlsx", sheetNames: ["First", "Second"] }, "pdf", hand],
  ["PNG to JPG", { format: "png", family: "image", image: picture }, "jpg", {}],
  ["JPEG to PNG", { format: "jpeg", family: "image", image: picture }, "png", hand],
  ["TIFF to PDF", { format: "tiff", family: "image", image: picture }, "pdf", {}],
  ["an animated GIF to PNG", { format: "gif", family: "image", image: { ...picture!, frames: 3 } }, "png", {}],
  ["SVG to PNG", { format: "svg", family: "image", image: picture }, "png", {}],
  ["WAV to FLAC", { format: "wav", family: "audio" }, "flac", hand],
  ["WAV to M4A", { format: "wav", family: "audio" }, "m4a", {}],
  ["a video to M4A", { format: "mov", family: "video", video: streams("video", "audio", "audio") }, "m4a", {}],
  ["a deck to PNG", { format: "pptx", family: "presentation", presentation: slides }, "png", { parts: true }],
  ["Word to HTML", { format: "docx", family: "document" }, "html", {}],
  ["Word to Markdown", { format: "docx", family: "document" }, "markdown", {}],
];

function show(info: Partial<DesktopInspection>, target: string, start: Partial<SettingValues> = {}, lang: Lang = "en") {
  render(<LivePanel phase={ready(info)} target={target} start={start} lang={lang} />);
  openAllSettings(lang);
}

describe("the Settings tab rows", () => {
  it("names the file's format alone while no target is chosen", () => {
    show({ format: "csv" }, "");
    expect(document.querySelector(".inspect__caption > span")?.textContent).toBe("CSV");
  });

  it.each(ROUTES)("draws every setting of %s once under All, and the everyday and hand-set ones under Everyday", (_, info, target, start) => {
    expect(targetsFor(info.format!)).toContain(target);
    const values = defaults(start);
    const route = routeSettings(inspection(info), target, { allSheets: false, allFrames: values.parts, codec: values.codec }).filter(isDrawn);
    const byHand = setByHand(route.map((row) => row.id), values);
    const placed = (rows: typeof route) => [...rows.map((row) => `${row.group}/${row.id}`), "saving/saveTo", "saving/ifExists"].sort();
    const shown = () =>
      settingRows()
        .map((row) => `${row.closest<HTMLElement>("[data-group]")!.dataset.group}/${row.dataset.setting}`)
        .sort();
    show(info, target, start);
    expect(shown()).toEqual(placed(route));
    expect([...inspector()!.querySelectorAll<HTMLElement>("[data-group]")].map((group) => group.dataset.group)).toEqual(
      [...SETTING_GROUPS.map(([group]) => group).filter((group) => route.some((row) => row.group === group)), "saving"],
    );
    chooseLevel("everyday");
    expect(shown()).toEqual(placed(route.filter((row) => row.level === "everyday" || byHand.includes(row.id))));
  });

  it("covers a route for every group of settings", () => {
    const groups = new Set(
      ROUTES.flatMap(([, info, target, start]) =>
        routeSettings(inspection(info), target, { allSheets: false, allFrames: !!start.parts, codec: start.codec ?? "snappy" }).map((row) => row.group),
      ),
    );
    expect([...groups].sort()).toEqual(SETTING_GROUPS.map(([group]) => group).filter((group) => group !== "saving").sort());
  });

  it("heads each group with its name and ends with Saving", () => {
    const t = makeTranslator("en");
    show({ format: "xlsx", sheetNames: ["First", "Second"] }, "pdf");
    const headings = within(inspector()!).getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent);
    expect(headings).toEqual([t("groupSelection"), t("groupPageLayout"), t("groupSaving")]);
    for (const group of inspector()!.querySelectorAll("section.inspect__group[aria-labelledby]")) {
      expect(document.getElementById(group.getAttribute("aria-labelledby")!)!.textContent).toBe(
        group.querySelector("h3")!.textContent,
      );
    }
  });

  it("names the route and counts the rows it lists, those of Saving too, and the ones set by hand", () => {
    show({ format: "csv" }, "parquet", { codec: "zstd" });
    const caption = [...inspector()!.querySelectorAll(".inspect__caption span")].map((part) => part.textContent);
    expect(caption).toEqual(["CSV → Parquet", "12 settings", "1 set by you"]);
    expect(settingRows()).toHaveLength(12);
  });

  it("says a fixed route has nothing to choose and still offers Saving", () => {
    const t = makeTranslator("en");
    show({ format: "docx", family: "document" }, "markdown");
    expect(within(inspector()!).getByText(t("adjustFixedSaving", { from: formatShortName("docx", t), to: formatShortName("markdown", t) }))).toBeTruthy();
    expect(settingRows().map((row) => row.dataset.setting)).toEqual(["saveTo", "ifExists"]);
    expect(within(inspector()!).queryByRole("button", { name: t("inspectResetAll") })).toBeNull();
  });

  it.each([
    ["DOCX → Markdown has nothing to choose but where it is saved.", { format: "docx", family: "document" }, "markdown"],
    [undefined, { format: "wav", family: "audio" }, "aiff"],
    [undefined, { format: "docx", family: "document" }, "html"],
  ] as const)("lets Adjust say so only when Inspect lists no setting either: %s", (said, info, target) => {
    render(<LivePanel phase={ready(info)} target={target} />);
    fireEvent.click(document.querySelector(".planline")!);
    const adjust = screen.getByRole("dialog");
    expect(within(adjust).queryByText(/nothing to choose/)?.textContent).toBe(said);
    expect(within(adjust).getByRole("combobox", { name: "Save to" })).toBeTruthy();
  });

  it("shows the sheet that was read, not a hidden first one", () => {
    show({ format: "xlsx", sheetNames: ["lookup", "Orders"], inspectedSheet: "Orders" }, "csv");
    expect(within(inspector()!).getByRole<HTMLSelectElement>("combobox", { name: "Sheet" }).value).toBe("Orders");
  });

  it("draws every label, the caption and the levels in Arabic", () => {
    const t = makeTranslator("ar");
    show({ format: "csv" }, "parquet", { codec: "zstd" }, "ar");
    const panel = inspector("ar")!;
    expect(within(panel).getByRole("textbox", { name: t("inspectFind") })).toBeTruthy();
    expect(within(panel).getAllByRole("radio").map((radio) => radio.textContent)).toEqual([t("inspectEveryday"), t("inspectAll")]);
    expect(panel.querySelector(".inspect__caption")!.textContent).toContain(t("inspectSettingCount", { count: 12 }));
    expect(panel.querySelector(".inspect__caption")!.textContent).toContain(t("inspectSetCount", { count: 1 }));
    expect(within(panel).getByLabelText(new RegExp(t("compression")))).toBeTruthy();
    expect(screen.queryByText("Reset all")).toBeNull();
  });
});
