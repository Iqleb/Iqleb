import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { makeTranslator } from "../i18n";
import { COMMAND_CONVERT_COMBINED_PDF, COMMAND_CONVERT_PLAN, COMMAND_PLAN_FOLDER, type BatchFileOutcome, type FolderPlan, type PlanItem } from "../ipc.generated";
import { DEFAULT_AUDIO_OPTIONS, DEFAULT_PDF_OPTIONS } from "../state";
import { ok } from "../testing/folderPlan";
import { useConversion } from "./useConversion";

const PLAN: FolderPlan = {
  root: "/d/shoot",
  files: [
    { path: "/d/shoot/day/a.csv", rel: "day/a.csv", bytes: 10, format: "csv", family: "tabular" },
    { path: "/d/shoot/b.csv", rel: "b.csv", bytes: 10, format: "csv", family: "tabular" },
    { path: "/d/shoot/x.jpg", rel: "x.jpg", bytes: 20, format: "jpeg", family: "image" },
    { path: "/d/shoot/y.jpg", rel: "y.jpg", bytes: 20, format: "jpeg", family: "image" },
  ],
};
const FAILED = "/d/shoot/day/a.csv";
const unwritten = (input: string, kind: string): BatchFileOutcome => ({ index: 0, input, ok: false, error: { kind, message: "", fields: {} } });

type Args = Parameters<typeof useConversion>[0];
const FIRST: Args = {
  t: makeTranslator("en"),
  target: "",
  setTarget: () => {},
  codec: "zstd",
  zstdLevel: "9",
  rowGroupSize: "5000",
  image: { quality: 60, lossless: false, stripMetadata: true },
  pdf: { ...DEFAULT_PDF_OPTIONS, pageSize: "a4", marginMm: 12 },
  audio: DEFAULT_AUDIO_OPTIONS,
  routes: { csv: { to: "parquet", updatedAt: 1 }, jpeg: { to: "pdf", updatedAt: 1 } },
  saving: { folder: "/out/first", onExisting: "number" },
};
const SINCE: Partial<Args> = {
  codec: "snappy",
  rowGroupSize: "",
  image: { quality: 90, lossless: false, stripMetadata: true },
  pdf: DEFAULT_PDF_OPTIONS,
  saving: { onExisting: "number" },
};

let first: BatchFileOutcome;
let sent: { command: string; args: Record<string, unknown> }[];

beforeEach(() => {
  sent = [];
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, { operationId: _, ...args }: { operationId?: string; items: PlanItem[] }) => {
    if (command === COMMAND_PLAN_FOLDER) return Promise.resolve(PLAN);
    if (command !== COMMAND_CONVERT_PLAN && command !== COMMAND_CONVERT_COMBINED_PDF) return Promise.resolve(null);
    const again = sent.some((each) => each.command === command);
    sent.push({ command, args });
    if (command === COMMAND_CONVERT_PLAN) return Promise.resolve(args.items.map((item) => (item.input === FAILED && !again ? first : ok(item.input))));
    return again ? Promise.resolve({ outputPath: "/out/first/x-combined.pdf", outputBytes: 3 }) : Promise.reject({ kind: "write", message: "", fields: {} });
  });
});

afterEach(cleanup);

async function opened() {
  const view = renderHook((args: Args) => useConversion(args), { initialProps: FIRST });
  act(() => view.result.current.openFolder("/d/shoot"));
  await waitFor(() => expect(view.result.current.phase.name).toBe("plan"));
  return view;
}

type View = Awaited<ReturnType<typeof opened>>;
const convert = async ({ result }: View) => {
  await act(async () => void result.current.convertPlan());
  await waitFor(() => expect(result.current.phase).toMatchObject({ finished: true }));
};

describe("a second start for the files of a finished folder run", () => {
  it.each<[string, string, (conversion: View["result"]["current"]) => void]>([
    ["a retry", "write", (conversion) => void conversion.retryPlan()],
    ["the rest of a stopped run", "cancelled", (conversion) => void conversion.convertRest()],
  ])("%s uses the settings and the folder of its run, whatever they are now", async (_, kind, again) => {
    first = unwritten(FAILED, kind);
    const view = await opened();
    await convert(view);
    view.rerender({ ...FIRST, ...SINCE });
    await act(async () => again(view.result.current));
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[0].args).toMatchObject({ codec: "zstd:9", rowGroupSize: 5000, mirror: { root: "/d/shoot" }, extras: { saving: { folder: "/out/first" } }, namedAfter: "/d/shoot" });
    expect(sent[1]).toEqual({ command: COMMAND_CONVERT_PLAN, args: { ...sent[0].args, items: [{ input: FAILED, to: "parquet" }] } });
  });

  it("sends the same pages for a PDF that was not written, with the settings of its run", async () => {
    first = ok(FAILED);
    const view = await opened();
    act(() => view.result.current.setOnePdf(true));
    await convert(view);
    view.rerender({ ...FIRST, ...SINCE });
    await act(async () => void view.result.current.retryPlan());
    await waitFor(() => expect(sent).toHaveLength(3));
    expect(sent[1].args).toMatchObject({ inputs: ["/d/shoot/x.jpg", "/d/shoot/y.jpg"], pdf: { pageSize: "a4", marginMm: 12 }, namedAfter: "/d/shoot" });
    expect(sent[2]).toEqual({ command: COMMAND_CONVERT_COMBINED_PDF, args: sent[1].args });
  });
});
