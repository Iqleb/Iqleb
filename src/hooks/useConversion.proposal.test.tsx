import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { COMMAND_INSPECT_FILE, type DesktopInspection } from "../ipc.generated";
import { XLSX_MAX_DATA_ROWS } from "../messages";
import { NO_DIALECT, type Dialect } from "../state";
import { proposeTarget, type Routes } from "../targets";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { inspection } from "../testing/inspection";
import { useConversion } from "./useConversion";

const PATH = "/d/shop.db";
const LOCKED = "/d/locked.xlsx";
const ROWS: Record<string, number> = { long: XLSX_MAX_DATA_ROWS + 1, short: 10 };

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: { sheet?: string }) =>
    Promise.resolve(
      command === COMMAND_INSPECT_FILE
        ? inspection({ format: "sqlite", sheetNames: ["short", "long"], rowCount: ROWS[args.sheet ?? "short"] })
        : null,
    ),
  );
});

afterEach(cleanup);

function setUp(routes: Routes = {}) {
  let target = "parquet";
  const view = renderHook(() =>
    useConversion({
      ...CONVERSION_ARGS,
      target,
      setTarget: (next) => {
        target = next;
        view.rerender();
      },
      propose: (format, offered, rows) => proposeTarget(format, offered, routes, null, rows),
    }),
  );
  return {
    result: view.result,
    target: () => target,
    pick: (next: string) => act(() => {
      target = next;
      view.rerender();
    }),
    open: (path: string, keepTarget = false) => act(() => view.result.current.openPath(path, undefined, keepTarget)),
    apply: (option: Partial<Dialect>) => act(() => view.result.current.applyDialect({ ...NO_DIALECT, ...option })),
    becomes: (phase: object) => waitFor(() => expect(view.result.current.phase).toMatchObject(phase)),
  };
}

async function opened(routes: Routes = {}, rows: number | null = ROWS.short, path = PATH, ...options: Partial<Dialect>[]) {
  const file = setUp(routes);
  const ready = (rowCount: number | null) => file.becomes({ name: "ready", info: { rowCount } });
  file.open(path);
  if (options.length > 0) await file.becomes({ name: "unread" });
  options.forEach(file.apply);
  await ready(rows);
  return {
    ...file,
    reload: async () => {
      await act(async () => void (await file.result.current.loadFile(PATH, null)));
      await ready(rows);
    },
    show: async (sheet: string) => {
      act(() => void file.result.current.loadFile(PATH, sheet));
      await ready(ROWS[sheet]);
    },
  };
}

describe("the proposed target when another table is shown", () => {
  it("follows the row count of the table", async () => {
    const file = await opened();
    expect(file.target()).toBe("xlsx");
    await file.show("long");
    expect(file.target()).toBe("csv");
    await file.show("short");
    expect(file.target()).toBe("xlsx");
  });

  it("keeps a target picked by hand", async () => {
    const file = await opened();
    file.pick("json");
    await file.show("long");
    expect(file.target()).toBe("json");
  });
});

describe.each<[string, DesktopInspection["format"], Partial<Dialect>, string, Record<string, string>]>([
  ["/d/ledger.fwf", "fwf", { fixedWidths: "3,4" }, "invalid-fixed-widths", {}],
  ["/d/ledger.dat", "fwf", { fixedWidths: "3,4" }, "invalid-fixed-widths", {}],
  ["/d/latin1.csv", "csv", { encoding: "windows-1252" }, "invalid-data", { detailTag: "not-utf8-delimited", byte: "0xE9", line: "2" }],
])("the proposed target of %s, which can't be read as it is", (path, format, option, kind, fields) => {
  const [name, value] = Object.entries(option)[0];
  const refused = { [name]: "utf-16le" };

  beforeEach(() => {
    mocks.invoke.mockImplementation((command: string, args: { path?: string; dialect?: Record<string, unknown> }) =>
      command !== COMMAND_INSPECT_FILE
        ? Promise.resolve(null)
        : args.path === LOCKED
          ? Promise.reject({ kind: "read-failed", message: "", fields: {} })
          : args.dialect?.[name] === value
            ? Promise.resolve(inspection({ format, rowCount: ROWS.short }))
            : Promise.reject({ kind, message: "", fields }),
    );
  });

  it("is the usual or the remembered one once the file is read", async () => {
    expect((await opened({}, ROWS.short, path, option)).target()).toBe("xlsx");
    expect((await opened({ [format]: { to: "json", updatedAt: 1 } }, ROWS.short, path, option)).target()).toBe("json");
  });

  it("is the usual one when the option is changed while the file is read", async () => {
    expect((await opened({}, ROWS.short, path, refused, option)).target()).toBe("xlsx");
  });

  it.each([
    ["refused", refused],
    ["emptied", {}],
  ])("stays as picked by hand when the option is changed, %s and repaired", async (_, changed) => {
    const file = await opened({}, ROWS.short, path, option);
    file.pick("json");
    file.apply(changed);
    await file.becomes({ name: "unread" });
    file.apply(option);
    await file.becomes({ name: "ready" });
    expect(file.target()).toBe("json");
  });

  it.each([
    ["stays the one chosen before it was opened", true, "json"],
    ["is still the usual one", false, "xlsx"],
  ])("%s after another file couldn't be opened", async (_, chosen, expected) => {
    const file = setUp();
    if (chosen) file.pick("json");
    file.open(path, chosen);
    await file.becomes({ name: "unread", path });
    if (!chosen) file.pick("json");
    file.open(LOCKED, !chosen);
    await waitFor(() => expect(file.result.current.notOpened).toMatchObject({ path: LOCKED }));
    file.apply(option);
    await file.becomes({ name: "ready", path });
    expect(file.target()).toBe(expected);
  });
});

describe("the proposed target of a PDF", () => {
  const remember = (to: string): Routes => ({ pdf: { to, updatedAt: 1 } });
  const holding = (tables: number) =>
    mocks.invoke.mockImplementation((command: string) =>
      Promise.resolve(
        command === COMMAND_INSPECT_FILE
          ? inspection({
              format: "pdf",
              pdf: { pages: 1, positionedText: 4, tables, images: 0, imageFallbackPages: 0, textPreview: "", diagnostics: [] },
            })
          : null,
      ),
    );

  it("needs no table when none was found", async () => {
    holding(0);
    for (const to of ["xlsx", "csv", "json", "parquet"]) {
      expect((await opened(remember(to), null)).target(), to).toBe("docx");
    }
  });

  it("is the remembered one when it can be written", async () => {
    holding(0);
    expect((await opened(remember("markdown"), null)).target()).toBe("markdown");
    holding(2);
    expect((await opened(remember("xlsx"), null)).target()).toBe("xlsx");
  });

  it("can still be changed to one that needs a table", async () => {
    holding(0);
    const file = await opened(remember("xlsx"), null);
    file.pick("xlsx");
    await file.reload();
    expect(file.target()).toBe("xlsx");
  });
});
