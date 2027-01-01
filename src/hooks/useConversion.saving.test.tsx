import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { COMMAND_CONVERT_COMBINED_PDF, COMMAND_CONVERT_PLAN, COMMAND_PLAN_FOLDER, type FolderPlan, type PlanItem } from "../ipc.generated";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";

const FOLDER = "D:\\out";
const SELECTION: FolderPlan = {
  files: [
    { path: "/d/a.png", rel: "a.png", bytes: 1, format: "png", family: "image" },
    { path: "/d/b.png", rel: "b.png", bytes: 1, format: "png", family: "image" },
  ],
};

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: { items?: PlanItem[] }) =>
    Promise.resolve(
      command === COMMAND_PLAN_FOLDER
        ? SELECTION
        : command === COMMAND_CONVERT_PLAN
          ? args.items!.map((item, index) => ({ index, input: item.input, ok: false, error: { kind: "read-failed", message: "", fields: {} } }))
          : { outputPath: `${FOLDER}\\a-combined.pdf` },
    ),
  );
});

afterEach(cleanup);

function conversion() {
  return renderHook(() =>
    useConversion({
      ...CONVERSION_ARGS,
      target: "",
      setTarget: vi.fn(),
      saving: { folder: FOLDER, onExisting: "replace" },
    }),
  ).result;
}

const sent = (command: string) =>
  mocks.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args.extras);

async function opened() {
  const result = conversion();
  act(() => result.current.openSelection(["/d/a.png", "/d/b.png"]));
  await vi.waitFor(() => expect(result.current.phase.name).toBe("plan"));
  return result;
}

const chosen = { saving: { folder: FOLDER, onExisting: "replace", keep: [] } };

describe("where several files are saved", () => {
  it("sends the folder and its If it exists rule with a plan and its retry", async () => {
    const result = await opened();
    await act(() => result.current.convertPlan());
    await act(() => result.current.retryPlan());
    expect(sent(COMMAND_CONVERT_PLAN)).toEqual([chosen, chosen]);
  });

  it("sends the folder and its If it exists rule with one PDF for all pictures", async () => {
    const result = await opened();
    act(() => {
      result.current.chooseKind("png", "pdf");
      result.current.setOnePdf(true);
    });
    await act(() => result.current.convertPlan());
    expect(sent(COMMAND_CONVERT_COMBINED_PDF)).toEqual([chosen]);
  });
});
