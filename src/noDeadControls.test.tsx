import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppShell } from "./components/AppShell";
import { ConvertingFace } from "./components/bar/ActionBar";
import { UnreadStage } from "./components/stage/UnreadStage";
import { I18nContext } from "./hooks/useI18n";
import { makeTranslator } from "./i18n";
import { COMMAND_APP_INFO } from "./ipc.generated";
import { loadAppInfo, setPlatform } from "./platform";
import { NO_DIALECT, type Phase } from "./state";
import { inspection } from "./testing/inspection";
import { notesDocx, reportPdf } from "./testing/outlineFixtures";
import { FAMILY_FIXTURES, captions, sound } from "./testing/stageFixtures";
import { historyEntry } from "./testing/sessionFixtures";
import { settingsControl } from "./testing/settingsControl";
import { PHASES, filePanel, framesPanel, pastPanel, sheetsPanel, sheetsPhase } from "./testing/stagePanels";
import { cancelled, folderPlan, ok, ready as planReady, running } from "./testing/folderPlan";
import { planItems } from "./components/plan/model";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: () => Promise.resolve("0.1.0") }));

HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
  this.setAttribute("open", "");
};

const t = makeTranslator("en");

function dead(button: HTMLButtonElement) {
  if (button.disabled || button.getAttribute("aria-disabled") === "true") return false;
  const key = Object.keys(button).find((name) => name.startsWith("__reactProps$"));
  const props = key ? (button as unknown as Record<string, { onClick?: unknown }>)[key] : {};
  return typeof props.onClick !== "function";
}

async function renderShell(phase: object, children: ReactNode = null) {
  invoke.mockImplementation((command: string) =>
    Promise.resolve(command === COMMAND_APP_INFO ? { version: "0.1.0", platform: "windows" } : null),
  );
  await loadAppInfo();
  setPlatform("windows");
  render(
    <I18nContext.Provider value={t}>
      <AppShell
        phase={phase as Phase}
        dragging={false}
        settings={settingsControl({ routes: { csv: { to: "parquet", updatedAt: 1 } } })}
        onOpen={vi.fn()}
        onOpenFolder={vi.fn()}
        onNew={vi.fn()}
      >
        {children}
      </AppShell>
    </I18nContext.Provider>,
  );
}

const deadNames = () =>
  [...document.querySelectorAll("button")].filter(dead).map((button) => button.getAttribute("aria-label") ?? button.textContent);

afterEach(cleanup);

describe("no dead controls", () => {
  it("finds a button that does nothing", () => {
    render(<button type="button">Nothing</button>);
    expect(deadNames()).toEqual(["Nothing"]);
  });

  it("has none on the idle screen", async () => {
    await renderShell({ name: "idle" });
    expect(document.querySelectorAll("button").length).toBe(12);
    expect(deadNames()).toEqual([]);
  });

  it("has none with a file open, on any Settings page, in Help or in the search", async () => {
    await renderShell({ name: "ready", path: "a.csv" });
    expect(document.querySelectorAll("button").length).toBe(10);
    expect(deadNames()).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    expect(deadNames()).toEqual([]);
    for (const page of ["settingsAppearance", "startPresets", "settingsKeyboard", "aboutTitle"] as const) {
      fireEvent.click(screen.getByRole("button", { name: new RegExp(`^${t(page)}`) }));
      expect(deadNames()).toEqual([]);
      fireEvent.click(screen.getByRole("button", { name: t("settingsBack") }));
    }
    fireEvent.click(screen.getByRole("button", { name: t("help") }));
    for (const tab of screen.getAllByRole("tab")) {
      fireEvent.click(tab);
      expect(tab.getAttribute("aria-selected")).toBe("true");
      expect(deadNames()).toEqual([]);
    }
    fireEvent.click(screen.getByRole("button", { name: "Iqleb 0.1.0" }));
    expect(screen.getByRole("heading", { level: 2, name: t("aboutTitle") })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: t("aboutNoticesOpen") }));
    expect(deadNames()).toEqual([]);
    fireEvent.click(screen.getAllByRole("button", { name: t("searchPlaceholder") })[0]);
    expect(screen.getByRole("dialog", { name: t("search") })).toBeTruthy();
    expect(deadNames()).toEqual([]);
  });

  it("has none while converting", async () => {
    await renderShell(
      { name: "converting", path: "a.csv" },
      <ConvertingFace operationId="1" percent={10} stageKey="rows" title="Converting" progressName="Converting a.csv" detail={null} note="note" cancelRequested={false} onCancel={vi.fn()} />,
    );
    expect((screen.getByRole("button", { name: t("newConversion") }) as HTMLButtonElement).disabled).toBe(false);
    expect(deadNames()).toEqual([]);
  });

  it.each(
    (() => {
      const plan = planReady();
      const items = planItems(plan);
      return [
        ["ready", plan],
        ["running", running(plan, [ok(items[0].input)])],
        ["done", running(plan, items.map((item) => ok(item.input)), true)],
        ["stopped", running(plan, [ok(items[0].input), ...items.slice(1).map((item) => cancelled(item.input))], true)],
        [
          "failed",
          running(plan, [{ ...ok(items[0].input), ok: false, error: { kind: "io", message: "", fields: {} } }, ...items.slice(1).map((item) => ok(item.input))], true),
        ],
      ] as const;
    })(),
  )("has none on the folder plan, with every file shown: %s", async (face, phase) => {
    await renderShell(phase, folderPlan(phase));
    expect(deadNames()).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: t("more") }));
    fireEvent.click(screen.getByRole("menuitem", { name: t("planShowEvery") }));
    expect(deadNames()).toEqual([]);
    if (face !== "ready") return;
    fireEvent.click(screen.getByRole("checkbox", { name: t("planSelectEvery") }));
    expect(screen.getByRole("group", { name: t("planSelection") })).toBeTruthy();
    expect(deadNames()).toEqual([]);
    fireEvent.click(document.querySelector<HTMLButtonElement>("button.planline")!);
    expect(screen.getByRole("dialog", { name: t("planSettingsTitle") })).toBeTruthy();
    expect(deadNames()).toEqual([]);
  });

  it("has none on the folder plan's output folder refusal", async () => {
    const plan = planReady();
    await renderShell(plan, folderPlan(plan, undefined, { error: { kind: "output-folder-missing", message: "", fields: { path: "/gone" } } }));
    expect(screen.getByRole("button", { name: t("saveToChoose") })).toBeTruthy();
    expect(deadNames()).toEqual([]);
  });

  it.each([
    ["a past conversion", { name: "past", entry: historyEntry() }, pastPanel(historyEntry())],
    [
      "a past conversion that failed",
      { name: "past", entry: historyEntry({ status: "failed", outputs: [], outputCount: 0, failedCount: 1, outputBytes: null, error: { kind: "io", message: "" } }) },
      pastPanel(historyEntry({ status: "failed", outputs: [], outputCount: 0, failedCount: 1, outputBytes: null, error: { kind: "io", message: "" } })),
    ],
    [
      "an unread file",
      { name: "unread", path: "/d/orders.csv", sheet: null },
      <UnreadStage
        phase={{ name: "unread", path: "/d/orders.csv", sheet: null }}
        rereading={false}
        target="parquet"
        dialect={NO_DIALECT}
        applyDialect={vi.fn()}
        columnTypesDefault="guessed"
        onReset={vi.fn()}
        error={{ kind: "duplicate-column", message: "", fields: { path: "/d/orders.csv", name: "id" } }}
      />,
    ],
    ["every sheet, converting", sheetsPhase(), sheetsPanel(false)],
    ["every sheet, finished", sheetsPhase(), sheetsPanel(true)],
    ["every frame, converting", sheetsPhase(), framesPanel(false)],
    ["every frame, finished", sheetsPhase(), framesPanel(true)],
  ] as const)("has none on the stage of %s", async (_stage, phase, panel) => {
    await renderShell(phase, panel);
    expect(document.querySelector(".filename")).toBeTruthy();
    expect(deadNames()).toEqual([]);
  });

  it.each([
    ["ready", { ...PHASES.ready, info: inspection({ rowCount: 2, fileBytes: 2048, suggestedDelimiter: ";" }) }],
    ["converting", PHASES.converting],
    ["done", PHASES.done],
  ] as const)("has none in Inspect, on either tab: %s", async (_face, phase) => {
    await renderShell(phase, filePanel(phase));
    fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
    expect(screen.getByRole("complementary", { name: t("inspector") })).toBeTruthy();
    expect(deadNames()).toEqual([]);
    for (const tab of screen.getAllByRole("tab")) {
      fireEvent.click(tab);
      expect(tab.getAttribute("aria-selected")).toBe("true");
      expect(deadNames()).toEqual([]);
    }
    fireEvent.click(screen.getByRole("button", { name: t("inspectClose") }));
    expect(screen.queryByRole("complementary", { name: t("inspector") })).toBeNull();
    expect(deadNames()).toEqual([]);
  });

  it("has no Fit, no 100% and no Result before converting on the picture stage, and no dead view choice after", async () => {
    const photo = inspection({ format: "png", family: "image", fileBytes: 2048, image: { width: 800, height: 600, colorType: "RGBA8", frames: 1 } });
    const names = () => [...document.querySelectorAll("button, [role=radio]")].map((control) => control.getAttribute("aria-label") ?? control.textContent);
    const ready = { name: "ready", path: "/d/photo.png", info: photo, sheet: null } as const;
    await renderShell(ready, filePanel(ready, {}, { target: "jpg" }));
    fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
    for (const name of ["Fit", "100%", "Result", "Original", "Side by side"]) expect(names()).not.toContain(name);
    expect(deadNames()).toEqual([]);
    cleanup();
    const done = { ...PHASES.done, path: "/d/photo.png", info: photo, to: "jpg", readBack: { ...photo, format: "jpeg" as const } };
    await renderShell(done, filePanel(done, {}, { target: "jpg" }));
    fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
    expect(screen.getAllByRole("radio").map((radio) => radio.textContent)).toEqual(["Result", "Original", "Side by side"]);
    for (const name of ["Fit", "100%"]) expect(names()).not.toContain(name);
    expect(deadNames()).toEqual([]);
  });

  it.each([
    ["presentation", FAMILY_FIXTURES.presentation, "pdf"],
    ["video", FAMILY_FIXTURES.video, "mp4"],
    ["audio", inspection({ format: "flac", family: "audio", fileBytes: 2048, audio: sound({ tags: [{ field: "title", value: "Night Drive" }] }) }), "mp3"],
    ["subtitle", inspection({ format: "ass", family: "subtitle", fileBytes: 2048, subtitle: captions({ markup: [{ key: "italic", label: "italic", count: 2 }] }) }), "srt"],
    ["archive", FAMILY_FIXTURES.archive, "tar"],
    ["font", FAMILY_FIXTURES.font, "ttf"],
    ["model", FAMILY_FIXTURES.model, "stl"],
    ["PDF", reportPdf(), "docx"],
    ["DOCX", notesDocx(), "pdf"],
  ] as const)("has none in the outline rail or the view switch of a %s, and no rail row that takes focus and leads nowhere", async (_family, info, target) => {
    const ready = { name: "ready", path: "/d/file.bin", info, sheet: null } as const;
    await renderShell(ready, filePanel(ready, {}, { target }));
    fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
    const rail = document.querySelector<HTMLElement>("nav[data-region=outline]")!;
    const sound = () => {
      expect(deadNames()).toEqual([]);
      for (const row of rail.querySelectorAll<HTMLElement>(".outline__row, dl.outline__facts *")) {
        expect(row.tagName === "BUTTON" || (!row.hasAttribute("tabindex") && !row.hasAttribute("role") && !row.onclick)).toBe(true);
      }
    };
    sound();
    for (const row of rail.querySelectorAll<HTMLButtonElement>("button.outline__row")) {
      fireEvent.click(row);
      expect(row.getAttribute("aria-current")).toBe("true");
    }
    for (const radio of document.querySelectorAll<HTMLElement>(".viewbar [role=radio]")) {
      fireEvent.click(radio);
      expect(radio.getAttribute("aria-checked")).toBe("true");
      sound();
    }
  });
});
