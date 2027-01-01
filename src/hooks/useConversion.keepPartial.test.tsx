import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import type { DesktopInspection } from "../ipc.generated";
import { inspection } from "../testing/inspection";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";

const deck = inspection({ format: "pptx", family: "presentation", presentation: { slides: 3 } as unknown as DesktopInspection["presentation"] });

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string) => (command === "inspect_file" ? Promise.resolve(deck) : new Promise(() => {})));
});

afterEach(cleanup);

describe("a run of every slide", () => {
  it.each([true, false])("keeps the choice it started with, so Cancel can say what happens to the files written (%s)", async (keep) => {
    const { result } = renderHook(() =>
      useConversion({
        ...CONVERSION_ARGS,
        target: "png",
        setTarget: vi.fn(),
      }),
    );
    act(() => result.current.openPath("/d/deck.pptx"));
    await vi.waitFor(() => expect(result.current.phase.name).toBe("ready"));
    act(() => {
      result.current.setAllFrames(true);
      result.current.setKeepPartial(keep);
    });
    act(() => void result.current.startConvert());
    expect(result.current.phase).toMatchObject({ name: "frames", slides: true, keepPartial: keep });
  });
});
