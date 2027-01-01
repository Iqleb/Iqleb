import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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
  COMMAND_CHOOSE_OUTPUT_FOLDER,
  COMMAND_CONVERT_COMBINED_PDF,
  COMMAND_CONVERT_PLAN,
  COMMAND_LOAD_SETTINGS,
  COMMAND_OPEN_OUTPUT_PATH,
  COMMAND_PLAN_FOLDER,
  type BatchFileOutcome,
  type PlanItem,
} from "./ipc.generated";
import type { ConvertArgs } from "./commandLine";
import { PLAN, ok } from "./testing/folderPlan";

const t = makeTranslator("en");
const FIRST = "/out/first";
const SECOND = "/out/second";
const broken = (input: string): BatchFileOutcome => ({ index: 0, input, ok: false, error: { kind: "write", message: "", fields: {} } });
const lossy = (input: string): BatchFileOutcome => ({ ...ok(input), noteDetails: [{ kind: "integerPrecision", key: null, columns: ["id"], count: 3 }] });

let stored: Record<string, unknown>;
let sent: { command: string; args: ConvertArgs }[];
let outcome: (input: string) => BatchFileOutcome;
let gone: string | null;

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
  stored = {};
  sent = [];
  outcome = ok;
  gone = null;
  mocks.openDialog.mockResolvedValue("/d/shoot");
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: ConvertArgs & { items: PlanItem[] }) => {
    if (command === COMMAND_LOAD_SETTINGS) return Promise.resolve(stored);
    if (command === COMMAND_PLAN_FOLDER) return Promise.resolve(PLAN);
    if (command === COMMAND_CHOOSE_OUTPUT_FOLDER) return Promise.resolve(SECOND);
    if (command !== COMMAND_CONVERT_PLAN && command !== COMMAND_CONVERT_COMBINED_PDF) return Promise.resolve(null);
    sent.push({ command, args });
    if (gone !== null && args.extras?.saving?.folder === gone) return Promise.reject({ kind: "output-folder-missing", message: "", fields: { path: gone } });
    return Promise.resolve(command === COMMAND_CONVERT_PLAN ? args.items.map((item) => outcome(item.input)) : { outputPath: "/d/shoot/x-combined.pdf", outputBytes: 3 });
  });
});

afterEach(cleanup);

const button = (name: string) => screen.findByRole("button", { name });
const press = async (name: string) => fireEvent.click(await button(name));
const drawn = (selector: string) =>
  waitFor(() => {
    const element = document.querySelector<HTMLElement>(selector);
    expect(element).not.toBeNull();
    return element!;
  });
const convert = async () => fireEvent.click(await drawn("button[data-plan-convert]"));
const bar = () => within(screen.getByRole("group", { name: "Conversion" }));

async function convertFolder() {
  render(<App />);
  await press(t("startOpenFolder"));
  await convert();
  await button(t("planChangeAgain"));
}

async function saveTo(folder: string) {
  await press(t("settings"));
  fireEvent.change(await screen.findByLabelText(t("saveTo")), { target: { value: folder } });
}

describe("a finished folder run once Save to has changed", () => {
  beforeEach(() => {
    stored = { saveTo: FIRST, recentFolders: [FIRST, SECOND] };
  });

  it("still says where it wrote, and Show in folder opens that folder", async () => {
    await convertFolder();
    expect(bar().getByText(FIRST)).toBeTruthy();
    await saveTo(SECOND);
    expect(bar().getByText(FIRST)).toBeTruthy();
    fireEvent.click(bar().getByRole("button", { name: t("showInFolder") }));
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_OPEN_OUTPUT_PATH, { path: FIRST });
  });

  it("writes the failed files where the others are", async () => {
    outcome = (input) => (input.endsWith("b.csv") ? broken(input) : ok(input));
    await convertFolder();
    await saveTo(SECOND);
    await press(t("planRetryFailed"));
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent.map(({ args }) => args.extras?.saving)).toEqual([
      { folder: FIRST, onExisting: "number" },
      { folder: FIRST, onExisting: "number" },
    ]);
  });
});

describe("a retry whose folder is gone", () => {
  it("writes into the folder chosen in its place, and the bar no longer names one folder for every file", async () => {
    stored = { saveTo: FIRST };
    outcome = (input) => (input.endsWith("b.csv") ? broken(input) : ok(input));
    await convertFolder();
    gone = FIRST;
    await press(t("planRetryFailed"));
    await press(t("saveToChoose"));
    outcome = ok;
    await press(t("planRetryFailed"));
    await waitFor(() => expect(sent.map(({ args }) => args.extras?.saving?.folder)).toEqual([FIRST, FIRST, SECOND]));
    await waitFor(() => expect(bar().getByText(t("planConverted", { count: 5, done: 5, total: 5 }))).toBeTruthy());
    expect(bar().queryByText(FIRST)).toBeNull();
    expect(bar().queryByText(SECOND)).toBeNull();
  });
});

describe("a folder run after one with One PDF", () => {
  it("shows each picture's own result, not a page of the PDF before", async () => {
    stored = { routes: { jpeg: { to: "pdf", updatedAt: 1 } } };
    const onePdf = async () => {
      fireEvent.click(await drawn("button.planline"));
      fireEvent.click(await screen.findByRole("switch", { name: t("planOnePdf") }));
    };
    render(<App />);
    await press(t("startOpenFolder"));
    await onePdf();
    await convert();
    await press(t("planChangeAgain"));
    await onePdf();
    await convert();
    await button(t("planChangeAgain"));
    expect(sent.map(({ command }) => command)).toEqual([COMMAND_CONVERT_PLAN, COMMAND_CONVERT_COMBINED_PDF, COMMAND_CONVERT_PLAN]);
    expect(document.querySelector("[data-one-pdf]")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: t("planShowFiles", { count: 2 }) }));
    expect(screen.queryByText(t("planOnePdfPage", { page: 1 }))).toBeNull();
    expect(screen.getByText("x.jpg.out")).toBeTruthy();
  });
});

describe("the end of a folder run with files that lost something", () => {
  it("is said aloud and written to the terminal with their number", async () => {
    stored = { terminalOpen: true };
    outcome = (input) => (input.endsWith(".csv") ? lossy(input) : ok(input));
    await convertFolder();
    const lost = t("planLossy", { count: 3 });
    expect(bar().getByText(lost)).toBeTruthy();
    await waitFor(() =>
      expect(document.querySelector(".frame > p[aria-live]:not([data-opened-file], [data-drag-heading])")!.textContent).toBe(
        `${t("planConverted", { count: 5, done: 5, total: 5 })} · ${lost}`,
      ),
    );
    expect(document.querySelector(".term")!.textContent).toContain(lost);
  });
});
