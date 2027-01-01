import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { COMMAND_PLAN_FOLDER, type FolderPlan } from "../ipc.generated";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";

const TABLES: FolderPlan = {
  root: "/d/month",
  files: [{ path: "/d/month/a.csv", rel: "a.csv", bytes: 10, format: "csv", family: "tabular" }],
};

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string) => Promise.resolve(command === COMMAND_PLAN_FOLDER ? TABLES : null));
});

afterEach(cleanup);

async function openTables(to: string) {
  const { result } = renderHook(() =>
    useConversion({
      ...CONVERSION_ARGS,
      target: "",
      setTarget: vi.fn(),
      columnTypesDefault: "byTarget",
      routes: { csv: { to, updatedAt: 1 } },
    }),
  );
  act(() => result.current.openFolder("/d/month"));
  await waitFor(() => expect(result.current.phase.name).toBe("plan"));
  return {
    choose: (allStrings: boolean) => act(() => result.current.applyDialect({ ...result.current.dialect, allStrings })),
    separate: () => act(() => result.current.applyDialect({ ...result.current.dialect, delimiter: ";" })),
    convertTo: (target: string) => act(() => result.current.chooseKind("csv", target)),
    everyText: () => result.current.request?.args.dialect?.allStrings,
  };
}

describe("a folder's column types", () => {
  it.each([
    ["every column as text", "parquet", "tsv", true],
    ["detected", "tsv", "parquet", false],
  ])("stay %s, as chosen by hand, when another text option is set under a target where that is the default", async (_, from, other, everyText) => {
    const folder = await openTables(from);
    expect(folder.everyText()).toBe(!everyText);
    folder.choose(everyText);
    folder.convertTo(other);
    folder.separate();
    folder.convertTo(from);
    expect(folder.everyText()).toBe(everyText);
  });

  it("follow the next target again once they are set back to the default by hand", async () => {
    const folder = await openTables("parquet");
    folder.choose(true);
    folder.choose(false);
    folder.convertTo("tsv");
    expect(folder.everyText()).toBe(true);
  });
});
