import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import type { DesktopInspection, SavingArgs } from "../ipc.generated";
import { inspection, picture } from "../testing/inspection";
import { deck } from "../testing/stageFixtures";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";

const workbook = inspection({ format: "xlsx", sheetNames: ["S1", "S2"] });
let opened: DesktopInspection;

beforeEach(() => {
  opened = workbook;
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string) => (command === "inspect_file" ? Promise.resolve(opened) : new Promise(() => {})));
});

afterEach(cleanup);

describe("where a run of every sheet is saved", () => {
  it("keeps the folder the run started with when the setting changes", async () => {
    const { result, rerender } = renderHook(
      ({ saving }: { saving: SavingArgs | undefined }) =>
        useConversion({
          ...CONVERSION_ARGS,
          target: "csv",
          setTarget: vi.fn(),
          saving,
        }),
      { initialProps: { saving: { folder: "/exports" } as SavingArgs | undefined } },
    );
    act(() => result.current.openPath("/d/book.xlsx"));
    await vi.waitFor(() => expect(result.current.phase.name).toBe("ready"));
    act(() => result.current.setAllSheets(true));
    act(() => void result.current.startConvert());
    expect(result.current.phase).toMatchObject({ name: "sheets", saveTo: "/exports" });
    rerender({ saving: undefined });
    expect(result.current.phase).toMatchObject({ name: "sheets", saveTo: "/exports" });
  });
});

describe("a run of every part of a file", () => {
  it.each([
    ["sheet", workbook, "csv", "setAllSheets", "convert_sheets"],
    ["frame", inspection({ format: "gif", family: "image", image: { ...picture!, frames: 2 } }), "png", "setAllFrames", "convert_frames"],
    ["slide", inspection({ format: "odp", family: "document", presentation: deck() }), "png", "setAllFrames", "convert_slides"],
  ] as const)("sends no picture size left over from a drawing with every %s", async (_, info, target, every, command) => {
    opened = info;
    const { result } = renderHook(() =>
      useConversion({
        ...CONVERSION_ARGS,
        target,
        setTarget: vi.fn(),
        image: { quality: 90, lossless: false, stripMetadata: false, svgSize: "2x" },
      }),
    );
    act(() => result.current.openPath(`/d/file.${info.format}`));
    await vi.waitFor(() => expect(result.current.phase.name).toBe("ready"));
    act(() => result.current[every](true));
    expect(result.current.request).toMatchObject({ command, args: { image: { quality: 90 } } });
    expect(result.current.request?.args.image?.svgSize).toBeUndefined();
  });
});
