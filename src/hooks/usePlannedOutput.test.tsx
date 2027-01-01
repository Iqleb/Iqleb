import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_PLAN_OUTPUT } from "../ipc.generated";
import { DEFAULT_SAVING } from "../saving";
import { usePlannedOutput } from "./usePlannedOutput";

const saving = { ...DEFAULT_SAVING, saveTo: "D:\\out" };
const planned = () => renderHook(() => usePlannedOutput("/d/scan.tiff", "pdf", saving)).result;

afterEach(() => {
  cleanup();
  mocks.invoke.mockReset();
});

describe("planned output", () => {
  it("asks for the name the conversion would reserve", async () => {
    const output = { path: "D:\\out\\scan.pdf", replaces: true, renamed: false };
    mocks.invoke.mockResolvedValue([output]);
    const result = planned();
    await waitFor(() => expect(result.current).toMatchObject({ output, refused: null }));
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_PLAN_OUTPUT, {
      inputs: ["/d/scan.tiff"],
      to: "pdf",
      mode: "files",
      saving: { folder: "D:\\out", onExisting: "number" },
    });
  });

  it.each(["output-folder-missing", "output-folder-not-a-folder", "output-folder-read-only"])(
    "keeps the refusal %s of the folder",
    async (kind) => {
      mocks.invoke.mockRejectedValue({ kind, message: "", fields: { path: "D:\\out" } });
      const result = planned();
      await waitFor(() => expect(result.current).toMatchObject({ output: null, refused: kind }));
    },
  );

  it("plans nothing, and blames no folder, for any other failure", async () => {
    mocks.invoke.mockRejectedValue({ kind: "internal", message: "", fields: {} });
    const result = planned();
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledOnce());
    expect(result.current).toMatchObject({ output: null, refused: null });
  });

  it("plans nothing without a file", () => {
    expect(renderHook(() => usePlannedOutput(null, "pdf", saving)).result.current).toMatchObject({ output: null, refused: null });
    expect(mocks.invoke).not.toHaveBeenCalled();
  });
});
