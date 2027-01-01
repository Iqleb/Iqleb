import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), openDialog: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: mocks.openDialog }));

import App from "./App";
import { makeTranslator } from "./i18n";
import {
  COMMAND_CONVERT_FILE,
  COMMAND_CONVERT_MEMBERS,
  COMMAND_CONVERT_PLAN,
  COMMAND_INSPECT_FILE,
  COMMAND_LOAD_SETTINGS,
  COMMAND_PLAN_FOLDER,
  COMMAND_PLAN_OUTPUT,
  type BatchFileOutcome,
  type DesktopInspection,
  type PlanItem,
} from "./ipc.generated";
import { PLAN, cancelled, ok } from "./testing/folderPlan";
import { inspection } from "./testing/inspection";
import { collection } from "./testing/stageFixtures";

const t = makeTranslator("en");
const broken = (input: string): BatchFileOutcome => ({ index: 0, input, ok: false, error: { kind: "write", message: "", fields: {} } });

let unfinished: (input: string) => BatchFileOutcome;
let opened: DesktopInspection;
let written: string[];

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
  written = [];
  mocks.openDialog.mockResolvedValue("/d/shoot");
  mocks.invoke.mockImplementation((command: string, args: { items: PlanItem[]; to: string }) => {
    const output = () => ({ path: `/d/a${written.length === 0 ? "" : ` (${written.length})`}.${args.to}`, replaces: false, renamed: written.length > 0 });
    if (command === COMMAND_PLAN_FOLDER) return Promise.resolve(PLAN);
    if (command === COMMAND_LOAD_SETTINGS) return Promise.resolve({ routes: { csv: { to: "json", updatedAt: 1 }, ttc: { to: "ttf", updatedAt: 1 } } });
    if (command === COMMAND_INSPECT_FILE) return Promise.resolve(opened);
    if (command === COMMAND_PLAN_OUTPUT) return Promise.resolve([output()]);
    if (command === COMMAND_CONVERT_MEMBERS) return Promise.reject({ kind: "write-failed", message: "", fields: {} });
    if (command === COMMAND_CONVERT_FILE) {
      const { path } = output();
      written.push(path);
      return Promise.resolve({ outputPath: path, rows: 1, notes: [], inputBytes: 10, outputBytes: 10, durationMs: 5 });
    }
    if (command === COMMAND_CONVERT_PLAN)
      return Promise.resolve(args.items.map(({ input }, at) => (at === 0 ? ok(input) : unfinished(input))));
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

const button = (name: string) => screen.findByRole("button", { name });
const drawnPlan = () => [...document.querySelectorAll("button.planline .planline__part")].map((part) => part.textContent).join(" · ");
const prompts = () => [...document.querySelectorAll(".term .cmd .ln__text")].map((line) => line.textContent);

async function convertFolder() {
  render(<App />);
  fireEvent.click(await button(t("terminal")));
  fireEvent.click(await button(t("startOpenFolder")));
  const convert = await button(t("convertFiles", { count: 5 }));
  const drawn = drawnPlan();
  fireEvent.click(convert);
  return drawn;
}

describe("the terminal's prompt line for a finished folder plan", () => {
  it.each([
    ["Convert the rest", cancelled, t("planConvertRest")],
    ["Try the failed files again", broken, t("planRetryFailed")],
  ])("repeats the plan line's sentence after %s", async (_, outcome, retry) => {
    unfinished = outcome;
    const drawn = await convertFolder();
    fireEvent.click(await button(retry));
    await waitFor(() => expect(prompts()).toHaveLength(2));
    expect(drawn).toContain(t("planNextToOriginal"));
    expect(prompts()).toEqual([`› ${drawn}`, `› ${drawn}`]);
  });
});

async function openFile(path: string, info: DesktopInspection) {
  mocks.openDialog.mockResolvedValue([path]);
  opened = info;
  render(<App />);
  fireEvent.click(await button(t("terminal")));
  fireEvent.click(await button(t("startOpenFiles")));
  await waitFor(() => expect(document.querySelector("button.planline")).not.toBeNull());
}

describe("the terminal's prompt line for one file", () => {
  it.each([
    ["Inspect is open", false],
    ["Inspect is closed", true],
  ])("says the plan line's sentence for every font of a collection while %s, and again after Try again", async (_, close) => {
    await openFile("/d/noto.ttc", inspection({ format: "ttc", family: "font" as never, font: collection(), columns: [] }));
    fireEvent.click(await button(t("inspect")));
    fireEvent.click(await screen.findByRole("radio", { name: t("inspectAll") }));
    fireEvent.click(await screen.findByLabelText(t("allMembers")));
    if (close) fireEvent.click(await button(t("inspect")));
    fireEvent.click(await button(t("convertMembers", { count: 4 })));
    fireEvent.click(await button(t("tryAgain")));
    await waitFor(() => expect(prompts()).toHaveLength(2));
    const said = `› ${t("planMembersAll")} · ${t("planNextToOriginal")}`;
    expect(prompts()).toEqual([said, said]);
  });

  it("does not repeat the first run's command after Convert again, because that name is taken", async () => {
    await openFile("/d/a.csv", inspection({ rowCount: 1, columns: [{ name: "id", type: "string" }] as never, sample: [["1"]] }));
    await act(async () => {});
    fireEvent.click(await button(t("convert")));
    fireEvent.click(await button(t("convertAgain")));
    await waitFor(() => expect(prompts()).toHaveLength(2));
    expect(written).toEqual(["/d/a.json", "/d/a (1).json"]);
    expect(prompts()[0]).toContain("-o /d/a.json");
    expect(prompts()[1]).toBe(`› ${t("planNextToOriginal")}`);
  });
});
