import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { COMMAND_CONVERT_PLAN, COMMAND_PLAN_FOLDER, type AppError, type BatchFileOutcome, type PlanItem } from "../ipc.generated";
import { entriesFor } from "../terminalLog";
import { PLAN, ok } from "../testing/folderPlan";
import { useConversion, type ConversionEvent } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";

const FILES = PLAN.files.filter((file) => file.format === "csv");
const SELECTION = { words: "planSelection" };
const failure = (kind: string): AppError => ({ kind, message: "", fields: {} });

let folder: string | undefined;
let convert: (items: PlanItem[]) => Promise<BatchFileOutcome[]>;

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: { items: PlanItem[] }) => {
    if (command === COMMAND_PLAN_FOLDER) return Promise.resolve({ root: folder, files: FILES });
    if (command === COMMAND_CONVERT_PLAN) return convert(args.items);
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

async function lastLine() {
  const events: ConversionEvent[] = [];
  const { result } = renderHook(() =>
    useConversion({
      ...CONVERSION_ARGS,
      target: "",
      setTarget: () => {},
      routes: { csv: { to: "parquet", updatedAt: 1 } },
      onRun: (event) => events.push(event),
    }),
  );
  act(() => result.current.openSelection(FILES.map((file) => file.path)));
  await waitFor(() => expect(result.current.phase.name).toBe("plan"));
  await act(async () => void result.current.convertPlan());
  await waitFor(() => expect(events).toHaveLength(2));
  return events.flatMap((event) => (event.kind === "started" ? [] : entriesFor(event))).at(-1);
}

describe("the name a run of several files carries into the terminal log", () => {
  it.each([
    ["rejected", failure("unsupported-input"), "failed"],
    ["cancelled", failure("cancelled"), "stopped"],
  ])("a %s run is called after its folder, and a selection without one is not called after its first file", async (_, error, kind) => {
    convert = () => Promise.reject(error);
    folder = undefined;
    expect(await lastLine()).toMatchObject({ kind, name: SELECTION });
    folder = PLAN.root;
    expect(await lastLine()).toMatchObject({ kind, name: "shoot" });
  });

  it("a finished run is called after its folder, and a selection without one is not called after its first file", async () => {
    convert = (items) => Promise.resolve(items.map((item) => ok(item.input)));
    folder = undefined;
    expect(await lastLine()).toMatchObject({ kind: "summary", name: SELECTION, ok: 3 });
    folder = PLAN.root;
    expect(await lastLine()).toMatchObject({ kind: "summary", name: "shoot", ok: 3 });
  });
});
