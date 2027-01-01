import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import { DEFAULT_AUDIO_OPTIONS } from "../state";
import { useSettings } from "./useSettings";

function load(settings: Record<string, unknown>) {
  mocks.invoke.mockImplementation((command: string) =>
    command === COMMAND_LOAD_SETTINGS ? Promise.resolve(settings) : Promise.resolve(undefined),
  );
}

const lastPatch = () =>
  mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_SAVE_SETTINGS).at(-1)?.[1].patch;

beforeEach(() => mocks.invoke.mockReset());
afterEach(cleanup);

describe("useSettings audio options", () => {
  it("hydrates saved audio options and saves a change", async () => {
    load({ audioSampleRate: 48_000, audioChannels: 1, audioFlacLevel: 8, audioQuality: "high", audioAuEncoding: "mulaw" });
    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.audio).toEqual({ sampleRate: 48_000, channels: 1, flacLevel: 8, quality: "high", auEncoding: "mulaw" });

    act(() => result.current.setAudio({ ...result.current.audio, channels: 2 }));
    await waitFor(() => expect(lastPatch()).toMatchObject({ audioChannels: 2, audioSampleRate: 48_000 }));

    act(() => result.current.setAudio({ ...result.current.audio, auEncoding: "alaw" }));
    await waitFor(() => expect(lastPatch()).toMatchObject({ audioAuEncoding: "alaw" }));
  });

  it("keeps the source for values the controls do not offer", async () => {
    load({ audioSampleRate: 12_345, audioChannels: 6, audioFlacLevel: 9, audioQuality: "best", audioAuEncoding: "adpcm" });
    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.audio).toEqual(DEFAULT_AUDIO_OPTIONS);
  });
});
