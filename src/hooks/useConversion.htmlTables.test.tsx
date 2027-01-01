import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { makeTranslator } from "../i18n";
import { COMMAND_INSPECT_FILE, type HistoryEntry } from "../ipc.generated";
import { DEFAULT_PDF_OPTIONS } from "../state";
import { proposeTarget } from "../targets";
import { inspection } from "../testing/inspection";
import { useConversion } from "./useConversion";

const PAGE = "/d/page.html";
const TABLES = ["table-1", "table-2"];

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: { htmlTables?: boolean }) =>
    Promise.resolve(
      command === COMMAND_INSPECT_FILE
        ? inspection(args.htmlTables ? { format: "htmltables", sheetNames: TABLES } : { format: "html", family: "document" })
        : null,
    ),
  );
});

afterEach(cleanup);

const start = () =>
  renderHook(() => {
    const [target, setTarget] = useState("");
    const conversion = useConversion({
      t: makeTranslator("en"),
      target,
      setTarget,
      propose: (format, offered, rows) => proposeTarget(format, offered, {}, null, rows),
      codec: "snappy",
      zstdLevel: "3",
      rowGroupSize: "",
      image: { quality: 90, lossless: false, stripMetadata: false },
      pdf: DEFAULT_PDF_OPTIONS,
    });
    return { ...conversion, target };
  }).result;

const reads = (result: ReturnType<typeof start>, format: string) =>
  waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path: PAGE, info: { format } }));

const inspections = () => mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_INSPECT_FILE).map(([, args]) => args);

it("reads a page as a document until its tables are asked for, and goes back", async () => {
  const result = start();
  act(() => result.current.openPath(PAGE));
  await reads(result, "html");
  expect(result.current.target).toBe("docx");

  act(() => result.current.readHtmlTables(true));
  await reads(result, "htmltables");
  expect(result.current.target).toBe("xlsx");

  act(() => result.current.readHtmlTables(false));
  await reads(result, "html");
  expect(result.current.target).toBe("docx");
  expect(inspections().map((args) => args.htmlTables)).toEqual([undefined, true, undefined]);
});

it("keeps reading tables when another table is chosen, and names it in the conversion", async () => {
  const result = start();
  act(() => result.current.openPath(PAGE));
  await reads(result, "html");
  act(() => result.current.readHtmlTables(true));
  await reads(result, "htmltables");
  act(() => void result.current.loadFile(PAGE, "table-2"));
  await reads(result, "htmltables");

  expect(inspections().at(-1)).toMatchObject({ path: PAGE, sheet: "table-2", htmlTables: true });
  expect(result.current.request).toMatchObject({
    command: "convert_file",
    formats: ["htmltables"],
    args: { input: PAGE, to: "xlsx", sheet: "table-2" },
  });
});

it("opens the same page as a document again", async () => {
  const result = start();
  act(() => result.current.openPath(PAGE));
  await reads(result, "html");
  act(() => result.current.readHtmlTables(true));
  await reads(result, "htmltables");
  act(() => result.current.openPath(PAGE));
  await reads(result, "html");
});

it("stays with the document when the page has no table", async () => {
  const result = start();
  act(() => result.current.openPath(PAGE));
  await reads(result, "html");
  const fields = { path: PAGE, detailTag: "html-tables-refused" };
  mocks.invoke.mockRejectedValueOnce({ kind: "read-failed", message: "it has no <table> element to read", fields });
  act(() => result.current.readHtmlTables(true));
  await waitFor(() => expect(result.current.error).toMatchObject({ kind: "read-failed", fields }));
  await reads(result, "html");
  expect(result.current.target).toBe("docx");
});

it.each([
  ["xlsx", true],
  ["docx", undefined],
])("reads a page again for a past conversion to %s", async (to, htmlTables) => {
  const result = start();
  const entry = { id: "r1", inputs: [PAGE], to } as unknown as HistoryEntry;
  act(() => result.current.openPast(entry));
  act(() => result.current.convertPastAgain());
  await waitFor(() => expect(inspections()).toHaveLength(1));
  expect(inspections()[0].htmlTables).toBe(htmlTables);
});
