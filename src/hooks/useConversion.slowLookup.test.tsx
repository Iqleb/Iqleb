import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  drop: null as null | ((event: { payload: { type: string; paths: string[] } }) => void),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: (handler: typeof mocks.drop) => {
      mocks.drop = handler;
      return Promise.resolve(() => {});
    },
  }),
}));

import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { inspection } from "../testing/inspection";

const CSV = "/d/orders.csv";
const FOLDER = "/d/reports";
const lookups = new Map<string, { resolve: (kinds: unknown[]) => void; reject: (error: object) => void }>();

beforeEach(() => {
  lookups.clear();
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args) => {
    if (command === "path_kinds") return new Promise((resolve, reject) => lookups.set(args.paths[0], { resolve, reject }));
    if (command === "plan_folder") return Promise.resolve({ root: args.paths[0], files: [] });
    return Promise.resolve(command === "inspect_file" ? inspection({ rowCount: 2 }) : null);
  });
});

afterEach(cleanup);

const setup = () => renderHook(() => useConversion({ ...CONVERSION_ARGS, target: "parquet", setTarget: vi.fn() })).result;
type Result = ReturnType<typeof setup>;
const drop = (path: string) => act(async () => mocks.drop?.({ payload: { type: "drop", paths: [path] } }));

describe.each(["fwf", "dat"])("a path ending in .%s on a slow drive", (extension) => {
  const slow = `/slow/a.${extension}`;
  const later = `/slow/b.${extension}`;
  const drive = () => lookups.get(slow)!;

  it.each([
    ["a file", () => drive().resolve(["file"])],
    ["nothing", () => drive().resolve([null])],
    ["unknown", () => drive().reject({ kind: "internal", message: "", fields: {} })],
  ])("asks for its layout at once, and goes on when it turns out to be %s", async (_, answer) => {
    const result = setup();
    await drop(slow);
    expect(result.current.phase).toMatchObject({ name: "unread", path: slow });
    await act(async () => answer());
    expect(result.current.phase).toMatchObject({ name: "unread", path: slow });
    expect(result.current.error).toBeNull();
  });

  it("opens as a folder once it turns out to be one, beside the file that was open", async () => {
    const result = setup();
    act(() => result.current.openPath(CSV));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    await drop(slow);
    await act(async () => drive().resolve(["folder"]));
    expect(result.current.phase).toMatchObject({ name: "plan", root: slow });
    expect(result.current.conversions.map(({ phase }) => phase.name)).toEqual(["ready", "plan"]);
  });

  it.each([
    ["a file", (result: Result) => act(async () => result.current.openPath(CSV)), { name: "ready", path: CSV }],
    ["a folder", (result: Result) => act(async () => result.current.openFolder(FOLDER)), { name: "plan", root: FOLDER }],
    ["another such path", () => drop(later), { name: "unread", path: later }],
  ])("leaves %s alone that was opened before it turns out to be a folder", async (_, open, shown) => {
    const result = setup();
    await drop(slow);
    await open(result);
    await act(async () => drive().resolve(["folder"]));
    expect(result.current.phase).toMatchObject(shown);
  });

  it("is not looked up when it was chosen in the file dialog", () => {
    const result = setup();
    act(() => result.current.openPath(slow));
    expect(result.current.phase).toMatchObject({ name: "unread", path: slow });
    expect(lookups.size).toBe(0);
  });
});
