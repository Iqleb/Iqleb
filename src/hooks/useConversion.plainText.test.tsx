import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { COMMAND_INSPECT_FILE, type DialectArgs } from "../ipc.generated";
import { NO_DIALECT } from "../state";
import { inspection } from "../testing/inspection";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: { dialect: DialectArgs }) =>
    Promise.resolve(
      command === COMMAND_INSPECT_FILE
        ? inspection(args.dialect.delimiter ? { format: "txt" } : { format: "plaintext", family: "document" })
        : null,
    ),
  );
});

afterEach(cleanup);

it("drops the table-only settings when a text file reads as prose again, and keeps its encoding", async () => {
  const { result } = renderHook(() =>
    useConversion({
      ...CONVERSION_ARGS,
      target: "docx",
      setTarget: () => {},
    }),
  );
  const reads = async (format: string) =>
    waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", info: { format } }));
  const table = { ...NO_DIALECT, encoding: "windows-1252", delimiter: ";", quote: "'", escape: "\\", comment: "#", noHeader: true };

  act(() => result.current.openPath("/d/letter.txt"));
  await reads("plaintext");
  act(() => result.current.applyDialect(table));
  await reads("txt");
  expect(result.current.dialect).toEqual(table);
  act(() => result.current.applyDialect({ ...table, delimiter: "" }));
  await reads("plaintext");

  expect(result.current.dialect).toEqual({ ...NO_DIALECT, encoding: "windows-1252" });
});
