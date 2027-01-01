import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { COMMAND_CONVERT_COMBINED_PDF, COMMAND_CONVERT_PLAN, COMMAND_PLAN_FOLDER, type PlanItem, type PlannedFile } from "../ipc.generated";
import { phasePath } from "../sessions/conversions";
import { ok } from "../testing/folderPlan";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";

const csv = (name: string): PlannedFile => ({ path: `/d/${name}`, rel: name, bytes: 10, format: "csv", family: "tabular" });
const jpg = (name: string): PlannedFile => ({ path: `/d/${name}`, rel: name, bytes: 10, format: "jpeg", family: "image" });
const HEIC: PlannedFile = { path: "/d/IMG.heic", rel: "IMG.heic", bytes: 5, skip: { kind: "unsupported", name: "HEIC", reason: "patent" } };

let files: PlannedFile[];
let broken: string | null;
let sent: { items?: PlanItem[]; inputs?: string[]; namedAfter: string | null }[];

beforeEach(() => {
  sent = [];
  broken = null;
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: { items: PlanItem[]; namedAfter: string | null }) => {
    if (command === COMMAND_PLAN_FOLDER) return Promise.resolve({ files });
    if (command !== COMMAND_CONVERT_PLAN && command !== COMMAND_CONVERT_COMBINED_PDF) return Promise.resolve(null);
    sent.push(args);
    if (command === COMMAND_CONVERT_COMBINED_PDF) return Promise.resolve({ outputPath: "/d/x-combined.pdf", outputBytes: 3 });
    return Promise.resolve(
      args.items.map(({ input }) => (input === broken ? { index: 0, input, ok: false, error: { kind: "write", message: "", fields: {} } } : ok(input))),
    );
  });
});

afterEach(cleanup);

async function opened(chosen: PlannedFile[]) {
  files = chosen;
  const { result } = renderHook(() =>
    useConversion({
      ...CONVERSION_ARGS,
      target: "",
      setTarget: () => {},
      routes: { csv: { to: "parquet", updatedAt: 1 }, jpeg: { to: "pdf", updatedAt: 1 } },
    }),
  );
  act(() => result.current.openSelection(chosen.map((file) => file.path)));
  await waitFor(() => expect(result.current.phase.name).toBe("plan"));
  return result;
}

type Shown = Awaited<ReturnType<typeof opened>>;
const convert = async (result: Shown) => {
  await act(async () => void result.current.convertPlan());
  await waitFor(() => expect(result.current.phase).toMatchObject({ finished: true }));
};
const stored = () => sent.map(({ items, inputs, namedAfter }) => namedAfter ?? inputs?.[0] ?? items?.[0].input);

describe("the name of a run of chosen files", () => {
  it("is that of the first file it converts, not of one it cannot read", async () => {
    const result = await opened([HEIC, csv("b.csv"), csv("c.csv")]);
    await convert(result);
    expect(stored()).toEqual(["/d/b.csv"]);
    expect(phasePath(result.current.phase)).toBe("/d/b.csv");
  });

  it("is that of the file tried again, for a second run of one file", async () => {
    broken = "/d/b.csv";
    const result = await opened([csv("a.csv"), csv("b.csv")]);
    await convert(result);
    broken = null;
    await act(async () => void result.current.retryPlan());
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(stored()).toEqual(["/d/a.csv", "/d/b.csv"]);
  });

  it("is that of the first picture, for the pictures joined into one PDF", async () => {
    const result = await opened([csv("a.csv"), jpg("x.jpg"), jpg("y.jpg")]);
    act(() => result.current.setOnePdf(true));
    await convert(result);
    expect(stored()).toEqual(["/d/a.csv", "/d/x.jpg"]);
    expect(phasePath(result.current.phase)).toBe("/d/a.csv");
  });
});
