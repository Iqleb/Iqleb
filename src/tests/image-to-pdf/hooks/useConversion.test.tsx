import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (event: string, handler: (event: { payload: unknown }) => void) => {
    mocks.listeners.set(event, handler);
    return Promise.resolve(() => {});
  },
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { useConversion } from "../../../hooks/useConversion";
import { ONE_PDF } from "../../../components/plan/model";
import {
  COMMAND_CANCEL_CONVERSION,
  COMMAND_CONVERT_COMBINED_PDF,
  COMMAND_CONVERT_FILE,
  COMMAND_CONVERT_PLAN,
  COMMAND_INSPECT_FILE,
  COMMAND_PLAN_FOLDER,
  type BatchFileOutcome,
  type DesktopInspection,
  type FolderPlan,
  type PlanItem,
} from "../../../ipc.generated";
import { COMBINED, IMAGES, PDF_DEFAULTS } from "../fixtures";
import { CONVERSION_ARGS } from "../../../testing/conversionArgs";
import { inspection } from "../../../testing/inspection";

const animation: DesktopInspection = inspection({
  format: "gif",
  family: "image",
  image: { width: 8, height: 8, colorType: "RGBA8", frames: 2 },
});

function renderConversion() {
  return renderHook(() =>
    useConversion({
      ...CONVERSION_ARGS,
      target: "pdf",
      setTarget: vi.fn(),
      pdf: PDF_DEFAULTS,
    }),
  );
}

function callOf(command: string) {
  return mocks.invoke.mock.calls.find(([name]) => name === command)?.[1];
}

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.listeners.clear();
});

afterEach(cleanup);

describe("useConversion single image to PDF", () => {
  it("sends every frame to one PDF instead of fanning out when the target is pdf", async () => {
    mocks.invoke.mockImplementation((command: string) =>
      Promise.resolve(command === COMMAND_INSPECT_FILE ? animation : COMBINED),
    );
    const { result } = renderConversion();
    act(() => result.current.openPath("C:/data/anim.gif"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    act(() => result.current.setAllFrames(true));

    await act(async () => {
      await result.current.startConvert();
    });

    expect(result.current.phase.name).toBe("done");
    expect(callOf(COMMAND_CONVERT_FILE)).toMatchObject({
      pdf: { pageSize: "original", marginMm: 0, allFrames: true },
    });
  });
});

describe("useConversion combining the pictures of a plan into one PDF", () => {
  const selection: FolderPlan = {
    files: IMAGES.map((path) => ({ path, rel: path.slice(path.lastIndexOf("/") + 1), bytes: 1000, format: path.endsWith(".png") ? "png" : path.endsWith(".jpg") ? "jpeg" : "gif", family: "image" })),
  };

  it("sends the pictures in listed order to one PDF and records one result", async () => {
    mocks.invoke.mockImplementation((command: string) =>
      Promise.resolve(command === COMMAND_PLAN_FOLDER ? selection : command === COMMAND_CONVERT_COMBINED_PDF ? COMBINED : []),
    );
    const { result } = renderConversion();
    act(() => result.current.openSelection(IMAGES));
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    act(() => {
      for (const format of ["png", "jpeg", "gif"]) result.current.chooseKind(format, "pdf");
      result.current.setOnePdf(true);
    });

    await act(async () => {
      await result.current.convertPlan();
    });

    expect(callOf(COMMAND_CONVERT_COMBINED_PDF)).toMatchObject({ inputs: IMAGES, pdf: { pageSize: "original", marginMm: 0 } });
    expect(callOf(COMMAND_CONVERT_PLAN)).toBeUndefined();
    expect(result.current.phase).toMatchObject({ name: "plan", finished: true, together: IMAGES, results: [{ input: ONE_PDF, ok: true, outputPath: COMBINED.outputPath }] });
  });

  it("records a failed one PDF as one failed result", async () => {
    mocks.invoke.mockImplementation((command: string) =>
      command === COMMAND_PLAN_FOLDER ? Promise.resolve(selection) : Promise.reject({ kind: "io", message: "disk full", fields: {} }),
    );
    const { result } = renderConversion();
    act(() => result.current.openSelection(IMAGES));
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    act(() => {
      for (const format of ["png", "jpeg", "gif"]) result.current.chooseKind(format, "pdf");
      result.current.setOnePdf(true);
    });

    await act(async () => {
      await result.current.convertPlan();
    });

    expect(result.current.phase).toMatchObject({ finished: true, results: [{ input: ONE_PDF, ok: false, error: { kind: "io" } }] });

    await act(async () => {
      await result.current.retryPlan();
    });

    expect(mocks.invoke.mock.calls.filter(([name]) => name === COMMAND_CONVERT_COMBINED_PDF)).toHaveLength(2);
  });
});

describe("useConversion combining pictures alongside other files", () => {
  const TABLE = "C:/pics/d.csv";
  const mixed: FolderPlan = {
    files: [
      ...IMAGES.map((path) => ({ path, rel: path.slice(path.lastIndexOf("/") + 1), bytes: 1000, format: "png" as const, family: "image" as const })),
      { path: TABLE, rel: "d.csv", bytes: 10, format: "csv" as const, family: "tabular" as const },
    ],
  };
  const broken = (items: PlanItem[]): BatchFileOutcome[] =>
    items.map((item, index) => ({ index, input: item.input, ok: false, error: { kind: "io", message: "", fields: {} } }));
  const callsOf = (command: string) => mocks.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

  async function combinedWithTable(combined: () => Promise<unknown> = () => Promise.resolve(COMBINED)) {
    mocks.invoke.mockImplementation((command: string, args: { items?: PlanItem[] }) =>
      command === COMMAND_PLAN_FOLDER
        ? Promise.resolve(mixed)
        : command === COMMAND_CONVERT_PLAN
          ? Promise.resolve(broken(args.items!))
          : command === COMMAND_CONVERT_COMBINED_PDF
            ? combined()
            : Promise.resolve(true),
    );
    const { result } = renderConversion();
    act(() => result.current.openSelection([...IMAGES, TABLE]));
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    act(() => {
      result.current.chooseKind("png", "pdf");
      result.current.setOnePdf(true);
    });
    return result;
  }

  it("a retry after the one PDF converted keeps its pages and its row", async () => {
    const result = await combinedWithTable();
    await act(async () => void (await result.current.convertPlan()));
    await act(async () => void (await result.current.retryPlan()));

    expect(callsOf(COMMAND_CONVERT_COMBINED_PDF)).toHaveLength(1);
    expect(callsOf(COMMAND_CONVERT_PLAN).map((args) => args.items.map((item: PlanItem) => item.input))).toEqual([[TABLE], [TABLE]]);
    expect(result.current.phase).toMatchObject({ finished: true, together: IMAGES, kept: [{ input: ONE_PDF, ok: true }] });
  });

  it("records the one PDF under its own run id and stops it by that id", async () => {
    let finish: (value: unknown) => void = () => {};
    const result = await combinedWithTable(() => new Promise((resolve) => (finish = resolve)));
    let running: Promise<void> = Promise.resolve();
    act(() => void (running = result.current.convertPlan()));
    await waitFor(() => expect(callsOf(COMMAND_CONVERT_COMBINED_PDF)).toHaveLength(1));
    const [plan] = callsOf(COMMAND_CONVERT_PLAN);
    const [combined] = callsOf(COMMAND_CONVERT_COMBINED_PDF);
    expect(combined.operationId).not.toBe(plan.operationId);
    await waitFor(() => expect(result.current.phase).toMatchObject({ operationId: combined.operationId }));

    await act(async () => void (await result.current.cancelQueue()));
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_CANCEL_CONVERSION, { operationId: combined.operationId });
    await act(async () => {
      finish(COMBINED);
      await running;
    });
    expect(result.current.phase).toMatchObject({ finished: true });
  });
});
