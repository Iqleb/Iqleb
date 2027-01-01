import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: () => Promise.resolve(() => {}),
  }),
}));

import {
  COMMAND_CONVERT_FILE,
  COMMAND_CONVERT_FRAMES,
  COMMAND_INSPECT_FILE,
  COMMAND_LOAD_SETTINGS,
  COMMAND_SAVE_SETTINGS,
} from "../ipc.generated";
import { useConversion } from "./useConversion";
import { useSettings } from "./useSettings";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { inspection } from "../testing/inspection";

const pngInspection = inspection({
  format: "png",
  family: "image",
  image: { width: 1, height: 1, colorType: "RGBA8", frames: 2 },
});

const ticked = { quality: 90, lossless: true, stripMetadata: true };

function renderConversion(target: string) {
  return renderHook(
    (props: { target: string }) =>
      useConversion({
        ...CONVERSION_ARGS,
        target: props.target,
        setTarget: vi.fn(),
        image: ticked,
      }),
    { initialProps: { target } },
  );
}

function callsTo(command: string) {
  return mocks.invoke.mock.calls.filter(([c]) => c === command);
}

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string) =>
    command === COMMAND_INSPECT_FILE ? Promise.resolve(pngInspection) : Promise.resolve([]),
  );
});

afterEach(cleanup);

describe.each(["jpg", "gif"])("lossless ticked on PNG then target %s", (lossy) => {
  it("sends lossless false for a single file", async () => {
    const { result, rerender } = renderConversion("png");
    act(() => result.current.openPath("a.png"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    rerender({ target: lossy });
    await act(async () => {
      await result.current.startConvert();
    });
    expect(callsTo(COMMAND_CONVERT_FILE)[0][1]).toMatchObject({
      to: lossy,
      image: { lossless: false },
    });
  });

  it("sends lossless false for every frame", async () => {
    const { result, rerender } = renderConversion("png");
    act(() => result.current.openPath("a.png"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    act(() => result.current.setAllFrames(true));
    rerender({ target: lossy });
    await act(async () => {
      await result.current.startConvert();
    });
    expect(callsTo(COMMAND_CONVERT_FRAMES)[0][1]).toMatchObject({ image: { lossless: false } });
  });
});

describe("lossless on a target that has a lossless mode", () => {
  it("is still sent", async () => {
    const { result } = renderConversion("png");
    act(() => result.current.openPath("a.png"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    await act(async () => {
      await result.current.startConvert();
    });
    expect(callsTo(COMMAND_CONVERT_FILE)[0][1]).toMatchObject({ image: { lossless: true } });
  });
});

describe("saved settings", () => {
  const lastSavedLossless = () => {
    const saves = callsTo(COMMAND_SAVE_SETTINGS);
    return (saves[saves.length - 1][1] as { patch: { imageLossless: boolean } }).patch
      .imageLossless;
  };

  async function hydrated() {
    mocks.invoke.mockImplementation((command: string) =>
      command === COMMAND_LOAD_SETTINGS
        ? Promise.resolve({ target: "png", imageLossless: true })
        : Promise.resolve(undefined),
    );
    const hook = renderHook(() => useSettings());
    await waitFor(() => expect(hook.result.current.loaded).toBe(true));
    return hook;
  }

  it("does not persist lossless for a lossy-only target", async () => {
    const { result } = await hydrated();
    act(() => result.current.setTarget("jpg"));
    await waitFor(() => expect(lastSavedLossless()).toBe(false));
  });

  it("persists lossless for a target that supports it", async () => {
    const { result } = await hydrated();
    act(() => result.current.setCodec("gzip"));
    await waitFor(() => expect(lastSavedLossless()).toBe(true));
  });
});
