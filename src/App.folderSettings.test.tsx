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
import type { ConvertArgs } from "./commandLine";
import { makeTranslator } from "./i18n";
import {
  COMMAND_CONVERT_COMBINED_PDF,
  COMMAND_CONVERT_PLAN,
  COMMAND_LOAD_SETTINGS,
  COMMAND_PLAN_FOLDER,
  type BatchFileOutcome,
  type FolderPlan,
  type PlanItem,
  type PlannedFile,
} from "./ipc.generated";
import { SETTINGS, type SettingId } from "./settingsRegistry";
import { ok } from "./testing/folderPlan";

const t = makeTranslator("en");
const LEFT_OVER = {
  codec: "zstd",
  zstdLevel: 9,
  rowGroupSize: 5000,
  imageQuality: 60,
  imageLossless: true,
  pdfPageSize: "a4",
  pdfMarginMm: 12,
  pdfOrientation: "landscape",
  pdfRepeatHeader: false,
  audioSampleRate: 16_000,
  audioChannels: 1,
  audioQuality: "small",
  audioFlacLevel: 8,
  audioAuEncoding: "mulaw",
};
const FAMILIES: Record<string, PlannedFile["family"]> = { csv: "tabular", json: "tabular", png: "image", jpeg: "image", gif: "image", mp3: "audio", wav: "audio", flac: "audio" };
const folder = (formats: readonly string[]): FolderPlan => ({
  root: "/d/mixed",
  files: formats.flatMap((format) =>
    ["a", "b"].map((name) => ({ path: `/d/mixed/${name}.${format}`, rel: `${name}.${format}`, bytes: 9, format: format as PlannedFile["format"], family: FAMILIES[format] })),
  ),
});
const broken = (input: string): BatchFileOutcome => ({ index: 0, input, ok: false, error: { kind: "write", message: "", fields: {} } });

let stored: Record<string, unknown>;
let plan: FolderPlan;
let sent: ConvertArgs[];
let outcome: (input: string) => BatchFileOutcome;

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
  sent = [];
  outcome = ok;
  mocks.openDialog.mockResolvedValue("/d/mixed");
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, { operationId: _, ...args }: ConvertArgs & { items: PlanItem[]; operationId?: string } = { items: [] }) => {
    if (command === COMMAND_LOAD_SETTINGS) return Promise.resolve(stored);
    if (command === COMMAND_PLAN_FOLDER) return Promise.resolve(plan);
    if (command !== COMMAND_CONVERT_PLAN && command !== COMMAND_CONVERT_COMBINED_PDF) return Promise.resolve(null);
    sent.push(args);
    return Promise.resolve(command === COMMAND_CONVERT_PLAN ? args.items.map((item) => outcome(item.input)) : { outputPath: "/d/mixed/a-combined.pdf", outputBytes: 3 });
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
const adjust = async () => fireEvent.click(await drawn("button.planline"));
const dialog = () => within(screen.getByRole("dialog", { name: t("planSettingsTitle") }));
const words = (selector = "") => [...document.querySelectorAll(`.planline__part${selector}`)].map((part) => part.textContent);
const rows = (selector = "") => [...document.querySelectorAll<HTMLElement>(`.adjust__group [data-setting]${selector}`)].map((row) => row.dataset.setting);

async function openFolder(routes: Record<string, string>, settings: Record<string, unknown>) {
  plan = folder(Object.keys(routes));
  stored = { ...settings, routes: Object.fromEntries(Object.entries(routes).map(([from, to]) => [from, { to, updatedAt: 1 }])) };
  render(<App />);
  await press(t("startOpenFolder"));
}

async function convert() {
  const before = sent.length;
  fireEvent.click(await drawn("button[data-plan-convert]"));
  await button(t("planChangeAgain"));
  expect(sent.length).toBeGreaterThan(before);
  return sent.slice(before);
}

async function plainRun(routes: Record<string, string>) {
  await openFolder(routes, {});
  await drawn("button.planline");
  expect(words("[data-set]")).toEqual([]);
  const plain = await convert();
  cleanup();
  return plain;
}

const at = (args: ConvertArgs, path: string) => path.split(".").reduce<unknown>((value, key) => (value as Record<string, unknown> | undefined)?.[key], args) ?? null;
const applied = (args: ConvertArgs, plain: ConvertArgs) =>
  SETTINGS.filter(({ ipc }) => ipc.some((path) => JSON.stringify(at(args, path)) !== JSON.stringify(at(plain, path)))).map(({ id }) => id);

describe("the settings an earlier file left changed, in a folder run", () => {
  it.each<[string, Record<string, string>, SettingId[]]>([
    ["tables to Parquet", { csv: "parquet" }, ["codec", "zstdLevel", "rowGroupSize"]],
    ["tables to PDF", { csv: "pdf" }, ["pageSize", "margin", "orientation", "repeatHeader"]],
    ["tables to a spreadsheet", { csv: "xlsx" }, []],
    ["pictures to JPEG", { png: "jpg" }, ["quality"]],
    ["pictures to WebP", { png: "webp" }, ["lossless"]],
    ["pictures to JPEG and to PNG", { png: "jpg", jpeg: "png" }, ["quality"]],
    ["pictures to PDF", { png: "pdf" }, ["pageSize", "margin"]],
    ["sound to WAV", { mp3: "wav" }, ["sampleRate", "channels"]],
    ["sound to FLAC", { mp3: "flac" }, ["sampleRate", "channels", "flacLevel"]],
    ["sound to AU", { mp3: "au" }, ["auEncoding"]],
    ["sound to M4A", { flac: "m4a" }, []],
    ["sound to WAV and to M4A", { mp3: "wav", flac: "m4a" }, []],
  ])("are applied when they are listed and only then, marked, named beside Convert and put back by Reset: %s", async (_, routes, ids) => {
    const [plain] = await plainRun(routes);
    await openFolder(routes, LEFT_OVER);
    await adjust();
    expect(rows("[data-set]")).toEqual(ids);
    expect(words("[data-set]")).toHaveLength(ids.length);
    const [args] = await convert();
    expect(applied(args, plain)).toEqual(ids.filter((id) => id !== "zstdLevel"));
    await press(t("planChangeAgain"));
    await adjust();
    if (ids.length > 0) fireEvent.click(dialog().getByRole("button", { name: t("adjustReset") }));
    expect(rows("[data-set]")).toEqual([]);
    expect(words("[data-set]")).toEqual([]);
    expect(await convert()).toEqual([plain]);
  });

  it("are not applied to pictures joined in one PDF, but for the page", async () => {
    const onePdf = async () => {
      await adjust();
      fireEvent.click(dialog().getByRole("switch", { name: t("planOnePdf") }));
    };
    await openFolder({ png: "pdf" }, {});
    await onePdf();
    const [plain] = await convert();
    cleanup();
    await openFolder({ png: "pdf" }, LEFT_OVER);
    await onePdf();
    expect(rows("[data-set]")).toEqual(["pageSize", "margin"]);
    const [args] = await convert();
    expect(applied(args, plain)).toEqual(["pageSize", "margin"]);
  });

  it("put every frame of an animation in the one PDF only while its switch is on", async () => {
    const turn = async (key: "planOnePdf" | "allFramesInPdf") => {
      await adjust();
      fireEvent.click(dialog().getByRole("switch", { name: t(key) }));
    };
    await openFolder({ gif: "pdf" }, {});
    await turn("planOnePdf");
    expect((await convert())[0].pdf?.allFrames).toBe(false);
    await press(t("planChangeAgain"));
    await turn("allFramesInPdf");
    expect((await convert())[0].pdf?.allFrames).toBe(true);
  });
});

describe("a setting chosen for the folder itself", () => {
  const field = (role: string, name: Parameters<typeof t>[0]) => dialog().getByRole(role, { name: t(name) });
  const pick = (name: Parameters<typeof t>[0], value: string) => fireEvent.change(field("combobox", name), { target: { value } });

  it.each<[string, Record<string, string>, () => void, SettingId[]]>([
    [
      "how text files are read",
      { csv: "json" },
      () => {
        pick("inputEncoding", "windows-1256");
        fireEvent.click(field("checkbox", "noHeader"));
        fireEvent.change(field("textbox", "delimiter"), { target: { value: ";" } });
        fireEvent.blur(field("textbox", "delimiter"));
      },
      ["encoding", "separator", "firstLine"],
    ],
    ["the types of their columns", { csv: "parquet" }, () => pick("settingColumnTypes", "text"), ["columnTypes"]],
    ["the PNG preset", { jpeg: "png" }, () => pick("pngPreset", "best"), ["pngPreset"]],
  ])("carries the mark, is named beside Convert, is applied and goes back with Reset: %s", async (_, routes, change, ids) => {
    const [plain] = await plainRun(routes);
    await openFolder(routes, {});
    await adjust();
    change();
    expect(rows("[data-set]")).toEqual(ids);
    expect(words("[data-set]")).toHaveLength(ids.length);
    const [args] = await convert();
    expect(applied(args, plain).sort()).toEqual([...ids].sort());
    await press(t("planChangeAgain"));
    await adjust();
    fireEvent.click(dialog().getByRole("button", { name: t("adjustReset") }));
    expect(rows("[data-set]")).toEqual([]);
    expect(words("[data-set]")).toEqual([]);
    expect(await convert()).toEqual([plain]);
  });

  it("follows the default of a new target again after Reset", async () => {
    await openFolder({ csv: "parquet" }, {});
    await adjust();
    pick("settingColumnTypes", "text");
    fireEvent.click(dialog().getByRole("button", { name: t("adjustReset") }));
    fireEvent.change(screen.getByRole("combobox", { name: "What CSV tables become" }), { target: { value: "tsv" } });
    expect(words("[data-set]")).toEqual([]);
    expect(at((await convert())[0], "dialect.allStrings")).toBe(true);
  });

  it.each<[string, Record<string, string>, () => void, string]>([
    ["a page of a table", { csv: "pdf" }, () => pick("pdfPageSize", "letter"), "A4"],
    ["a page of a picture", { png: "pdf" }, () => pick("pdfPageSize", "letter"), t("pdfPageSizeOriginal")],
    ["columns that become text", { csv: "tsv" }, () => pick("settingColumnTypes", "detected"), "Every column as text"],
    ["columns that become Parquet", { csv: "parquet" }, () => pick("settingColumnTypes", "text"), "Detected"],
  ])("says what the default of this folder is: %s", async (_, routes, change, value) => {
    await openFolder(routes, {});
    await adjust();
    change();
    expect(rows("[data-set]")).toHaveLength(1);
    expect(document.querySelector(".adjust__group [data-set]")?.outerHTML).toContain(t("setDefaultTitle", { value }));
  });

  it.each([
    ["detects column types although the last file went to a text table", "parquet", "psv", false],
    ["reads every column as text when all of them become text tables, although the last file did not", "tsv", "parquet", true],
  ])("%s", async (_, to, target, allStrings) => {
    await openFolder({ csv: to }, { target });
    await adjust();
    expect(rows("[data-set]")).toEqual([]);
    expect(at((await convert())[0], "dialect.allStrings")).toBe(allStrings);
  });
});

describe("a retry of a folder run", () => {
  it("applies no sample rate that its run left out because one of its formats has none", async () => {
    outcome = (input) => (input === "/d/mixed/a.mp3" ? broken(input) : ok(input));
    await openFolder({ mp3: "wav", flac: "m4a" }, LEFT_OVER);
    await convert();
    await press(t("planRetryFailed"));
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent.map((args) => at(args, "audio.sampleRate"))).toEqual([null, null]);
  });
});
