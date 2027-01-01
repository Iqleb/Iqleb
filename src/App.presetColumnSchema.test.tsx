import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { inspection } from "./testing/inspection";
import { columns, typedTable } from "./testing/tableViews";
import type { DesktopInspection, NoteDetail, UiType } from "./ipc.generated";

const mocks = vi.hoisted(() => ({
  settings: {} as Record<string, unknown>,
  history: [] as unknown[],
  dialogPick: [] as (string[] | string | null | Promise<string[] | string | null>)[],
  reads: [] as { args: unknown; answer: (info: unknown) => void; refuse: (error: unknown) => void }[],
  converts: [] as { command: string; args: unknown; answer: (out: unknown) => void }[],
  saves: [] as Record<string, unknown>[],
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string, args: Record<string, unknown>) => {
    if (command === "inspect_file") {
      return new Promise((answer, refuse) => mocks.reads.push({ args, answer, refuse }));
    }
    if (command === "convert_file") {
      return new Promise((answer) => mocks.converts.push({ command, args, answer }));
    }
    if (command === "load_settings") return Promise.resolve(mocks.settings);
    if (command === "save_settings") {
      mocks.saves.push(args.patch as Record<string, unknown>);
      return Promise.resolve(null);
    }
    if (command === "load_history") return Promise.resolve(mocks.history);
    if (command === "path_kinds") return Promise.resolve(["folder"]);
    if (command === "plan_folder") return Promise.resolve({ root: "/folder", files: [] });
    if (command === "file_sizes" || command === "icon_fits") return Promise.resolve([]);
    return Promise.resolve(null);
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: () => {
    const next = mocks.dialogPick.length > 0 ? mocks.dialogPick.shift()! : null;
    return next instanceof Promise ? next : Promise.resolve(next);
  },
}));

import App from "./App";

const csvInfo = (cols: [string, UiType][], noteDetails: NoteDetail[] = []) =>
  inspection({ ...typedTable("csv", { columns: columns(...cols) }), noteDetails });

const parquetInfo = (cols: [string, UiType][]) =>
  inspection({
    ...typedTable("parquet", { columns: columns(...cols) }),
    format: "parquet",
  });

async function answerRead(info: DesktopInspection) {
  await waitFor(() => expect(mocks.reads.length).toBeGreaterThan(0));
  await act(async () => mocks.reads.shift()!.answer(info));
}

function openPresetsPage() {
  if (!document.querySelector(".endpanel")) {
    fireEvent.click(document.querySelector(".topbar [data-action='settings']")!);
  }
  const nav = document.querySelector("[data-nav='presets']");
  if (nav) fireEvent.click(nav);
}

function chooseColumnType(columnIndex: number, typeIndex: number) {
  fireEvent.click(document.querySelectorAll(".data__typebtn")[columnIndex]);
  const item = within(screen.getByRole("menu")).getAllByRole("menuitemradio")[typeIndex];
  fireEvent.click(item);
}

beforeEach(() => {
  mocks.settings = { columnTypesDefault: "guessed", firstLightSeen: true };
  mocks.history = [];
  mocks.dialogPick = [];
  mocks.reads = [];
  mocks.converts = [];
  mocks.saves = [];
  window.localStorage.clear();
  window.localStorage.setItem("iqleb.language", "en");
});

afterEach(cleanup);

describe("App preset columnSchema", () => {
  it("saves columnSchema for delimited-text conversions with overrides and omits for Parquet", async () => {
    mocks.dialogPick = [["/d/orders.csv"], ["/d/table.parquet"]];
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Open files" }));
    await answerRead(csvInfo([["qty", "integer"], ["note", "string"]]));
    await waitFor(() => expect(document.querySelector(".data__typebtn")).not.toBeNull());

    chooseColumnType(1, 1);
    await answerRead(csvInfo([["qty", "integer"], ["note", "integer"]]));

    openPresetsPage();
    fireEvent.change(screen.getByRole("textbox", { name: "Preset name" }), { target: { value: "TypedCSV" } });
    fireEvent.click(screen.getByRole("button", { name: "Save as preset" }));

    const savedCsvPreset = mocks.saves.at(-1)!.presets as Record<string, unknown>[];
    expect(savedCsvPreset[0]).toMatchObject({
      name: "TypedCSV",
      columnSchema: { version: 1, columns: { note: "int64" } },
    });

    fireEvent.keyDown(document.body, { key: "o", code: "KeyO", ctrlKey: true });
    await answerRead(parquetInfo([["qty", "integer"], ["note", "string"]]));
    openPresetsPage();
    fireEvent.change(screen.getByRole("textbox", { name: "Preset name" }), { target: { value: "ParquetFile" } });
    fireEvent.click(screen.getByRole("button", { name: "Save as preset" }));

    const savedAll = mocks.saves.at(-1)!.presets as Record<string, unknown>[];
    expect(savedAll[1]).not.toHaveProperty("columnSchema");
  });

  it("maps matching columns on apply, re-inspects with declared types, sends ConvertExtras.columnTypes, and warns on missing columns", async () => {
    mocks.settings = {
      columnTypesDefault: "guessed",
      firstLightSeen: true,
      presetsVersion: 3,
      presets: [
        {
          id: "p1",
          name: "Orders",
          target: "parquet",
          options: { kind: "tabular", codec: "snappy", zstdLevel: 3, rowGroupSize: 122880 },
          columnTypesDefault: "guessed",
          columnSchema: { version: 1, columns: { qty: "int64", bad_col: "boolean", missing_a: "date32", missing_b: "text" } },
        },
      ],
    };
    mocks.dialogPick = [["/d/orders.csv"]];
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Open files" }));
    await answerRead(csvInfo([["qty", "string"], ["bad_col", "string"], ["qty", "string"]]));
    await waitFor(() => expect(document.querySelector(".targetlist__button")).not.toBeNull());

    openPresetsPage();
    fireEvent.click(screen.getByRole("button", { name: "Apply Orders" }));

    await waitFor(() => expect(mocks.reads).toHaveLength(1));
    expect(mocks.reads[0].args).toMatchObject({
      columnTypes: [
        { name: "qty", readAs: "int64" },
        { name: "bad_col", readAs: "boolean" },
      ],
    });
    const statusText = document.querySelector(".endpanel [role='status']")!.textContent!;
    expect(statusText).toContain("missing_a");
    expect(statusText).toContain("missing_b");

    await answerRead(
      csvInfo(
        [["qty", "integer"], ["bad_col", "string"], ["qty", "integer"]],
        [{ kind: "declaredTypeFallback", key: "Boolean", columns: ["bad_col"], count: 2 }] as unknown as NoteDetail[],
      ),
    );

    const token = document.querySelector("#notice-token")!;
    expect(token).not.toBeNull();
    fireEvent.click(token);
    const popover = screen.getByRole("dialog");
    expect(popover.textContent).toContain("missing_a");
    expect(popover.textContent).toContain("missing_b");
    expect(popover.textContent).toContain("bad_col is kept as text");

    fireEvent.click(screen.getByRole("button", { name: "Convert" }));
    await waitFor(() => expect(mocks.converts).toHaveLength(1));
    expect(mocks.converts[0].args).toMatchObject({
      extras: {
        columnTypes: [
          { name: "qty", readAs: "int64" },
          { name: "bad_col", readAs: "boolean" },
        ],
      },
    });
  });

  it("emits an incompatible-reader warning in FilePanel notices and PresetsPage when applied to a non-delimited file", async () => {
    mocks.settings = {
      columnTypesDefault: "guessed",
      firstLightSeen: true,
      presetsVersion: 3,
      presets: [
        {
          id: "p1",
          name: "Orders",
          target: "xlsx",
          options: { kind: "tabular", codec: "snappy", zstdLevel: 3, rowGroupSize: 122880 },
          columnSchema: { version: 1, columns: { qty: "int64" } },
        },
      ],
    };
    mocks.dialogPick = [["/d/data.parquet"]];
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Open files" }));
    await answerRead(parquetInfo([["qty", "integer"]]));

    openPresetsPage();
    fireEvent.click(screen.getByRole("button", { name: "Apply Orders" }));

    expect(mocks.reads).toHaveLength(0);
    const statusText = document.querySelector(".endpanel [role='status']")!.textContent!;
    expect(statusText).toContain("Parquet");
    const token = document.querySelector("#notice-token")!;
    expect(token).not.toBeNull();
    fireEvent.click(token);
    expect(screen.getByRole("dialog").textContent).toContain("Parquet");
  });

  it("applies pendingColumnSchema after opening a file via Settings Presets and clears on canceled dialog or reset", async () => {
    const preset = {
      id: "p1",
      name: "Orders",
      target: "parquet",
      options: { kind: "tabular", codec: "snappy", zstdLevel: 3, rowGroupSize: 122880 },
      columnTypesDefault: "guessed",
      columnSchema: { version: 1, columns: { qty: "int64", absent: "date32" } },
    };
    mocks.settings = {
      columnTypesDefault: "guessed",
      firstLightSeen: true,
      presetsVersion: 3,
      presets: [preset],
    };
    mocks.history = [
      {
        id: "h1",
        name: "old.csv",
        inputs: ["/d/old.csv"],
        inputCount: 1,
        outputs: ["/d/old.parquet"],
        outputCount: 1,
        failedCount: 0,
        from: "csv",
        to: "parquet",
        status: "done",
        startedAt: 1,
        finishedAt: 2,
        durationMs: 1,
        inputBytes: 10,
        outputBytes: 10,
        error: null,
        options: {},
        verification: null,
      },
    ];
    mocks.dialogPick = [null, ["/d/plain.csv"], ["/d/fromPreset.csv"]];
    render(<App />);

    await screen.findByRole("button", { name: "Open files" });
    openPresetsPage();
    fireEvent.click(screen.getByRole("button", { name: "Apply Orders" }));
    await act(async () => {});

    fireEvent.click(screen.getByRole("button", { name: "Open files" }));
    await answerRead(csvInfo([["qty", "string"]]));
    await act(async () => {});
    expect(mocks.reads).toHaveLength(0);
    expect(document.querySelector("#notice-token")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Choose another file" }));
    openPresetsPage();
    fireEvent.click(screen.getByRole("button", { name: "Apply Orders" }));
    await answerRead(csvInfo([["qty", "string"]]));

    await waitFor(() => expect(mocks.reads).toHaveLength(1));
    expect(mocks.reads[0].args).toMatchObject({ columnTypes: [{ name: "qty", readAs: "int64" }] });
    await answerRead(csvInfo([["qty", "integer"]]));

    const token = document.querySelector("#notice-token")!;
    expect(token).not.toBeNull();
    fireEvent.click(token);
    expect(screen.getByRole("dialog").textContent).toContain("absent");
  });

  it("clears pendingColumnSchema when opening a folder or resetting before inspection finishes", async () => {
    const preset = {
      id: "p1",
      name: "Orders",
      target: "parquet",
      options: { kind: "tabular", codec: "snappy", zstdLevel: 3, rowGroupSize: 122880 },
      columnSchema: { version: 1, columns: { qty: "int64" } },
    };
    mocks.settings = {
      columnTypesDefault: "guessed",
      firstLightSeen: true,
      presetsVersion: 3,
      presets: [preset],
    };
    let resolvePendingDialog!: (value: string[] | null) => void;
    const pendingDialog = new Promise<string[] | null>((resolve) => {
      resolvePendingDialog = resolve;
    });
    mocks.dialogPick = [["/d/first.csv"], ["/d/second.csv"], pendingDialog, "/folder", ["/d/third.csv"]];
    render(<App />);
    await screen.findByRole("button", { name: "Open files" });

    openPresetsPage();
    fireEvent.click(screen.getByRole("button", { name: "Apply Orders" }));
    await waitFor(() => expect(mocks.reads).toHaveLength(1));

    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    mocks.reads.shift();
    fireEvent.click(document.querySelector(".endpanel [data-action='closePanel']")!);

    fireEvent.click(screen.getByRole("button", { name: "Open files" }));
    await answerRead(csvInfo([["qty", "string"]]));
    await act(async () => {});
    expect(mocks.reads).toHaveLength(0);

    fireEvent.click(screen.getByRole("button", { name: "Choose another file" }));
    openPresetsPage();
    fireEvent.click(screen.getByRole("button", { name: "Apply Orders" }));
    await act(async () => {});
    fireEvent.click(document.querySelector(".endpanel [data-action='closePanel']")!);

    fireEvent.click(screen.getByRole("button", { name: "Open a folder" }));
    await waitFor(() => expect(document.querySelector(".topbar [data-action='newConversion']")).not.toBeNull());
    await act(async () => {
      resolvePendingDialog(["/d/late.csv"]);
    });
    fireEvent.click(document.querySelector(".topbar [data-action='newConversion']")!);
    fireEvent.click(await screen.findByRole("button", { name: "Open files" }));
    await answerRead(csvInfo([["qty", "string"]]));
    await act(async () => {});
    expect(mocks.reads).toHaveLength(0);
  });

  it("preserves text default for unspecified columns when applying a preset with columnTypesDefault text", async () => {
    mocks.settings = {
      columnTypesDefault: "guessed",
      firstLightSeen: true,
      presetsVersion: 3,
      presets: [
        {
          id: "p1",
          name: "MostlyText",
          target: "parquet",
          options: { kind: "tabular", codec: "snappy", zstdLevel: 3, rowGroupSize: 122880 },
          columnTypesDefault: "text",
          columnSchema: { version: 1, columns: { qty: "int64" } },
        },
      ],
    };
    mocks.dialogPick = [["/d/orders.csv"]];
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Open files" }));
    await answerRead(csvInfo([["qty", "string"], ["note", "string"]]));

    openPresetsPage();
    fireEvent.click(screen.getByRole("button", { name: "Apply MostlyText" }));

    await waitFor(() => expect(mocks.reads).toHaveLength(1));
    expect(mocks.reads[0].args).toMatchObject({
      dialect: { allStrings: false },
      columnTypes: [
        { name: "qty", readAs: "int64" },
        { name: "note", readAs: "text" },
      ],
    });
  });

  it("keeps pendingColumnSchema alive when readBack resolves in done while file dialog is open", async () => {
    mocks.settings = {
      columnTypesDefault: "guessed",
      firstLightSeen: true,
      presetsVersion: 3,
      presets: [
        {
          id: "p1",
          name: "Orders",
          target: "parquet",
          options: { kind: "tabular", codec: "snappy", zstdLevel: 3, rowGroupSize: 122880 },
          columnTypesDefault: "guessed",
          columnSchema: { version: 1, columns: { qty: "int64" } },
        },
      ],
    };
    let resolveNextDialog!: (value: string[] | null) => void;
    const nextDialog = new Promise<string[] | null>((resolve) => {
      resolveNextDialog = resolve;
    });
    mocks.dialogPick = [["/d/first.csv"], nextDialog];
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Open files" }));
    await answerRead(csvInfo([["qty", "integer"]]));

    fireEvent.click(screen.getByRole("button", { name: "Convert" }));
    await waitFor(() => expect(mocks.converts).toHaveLength(1));
    await act(async () => {
      mocks.converts.shift()!.answer({
        outputPath: "/d/first.parquet",
        outputBytes: 100,
        rowCount: 1,
        columnCount: 1,
        durationMs: 5,
        notes: [],
        noteDetails: [],
        skippedEmptySheet: false,
      });
    });

    await waitFor(() => expect(mocks.reads).toHaveLength(1));
    openPresetsPage();
    fireEvent.click(screen.getByRole("button", { name: "Apply Orders" }));
    await act(async () => {});

    await answerRead(parquetInfo([["qty", "integer"]]));

    await act(async () => {
      resolveNextDialog(["/d/second.csv"]);
    });

    await answerRead(csvInfo([["qty", "string"]]));
    await waitFor(() => expect(mocks.reads).toHaveLength(1));
    expect(mocks.reads[0].args).toMatchObject({
      path: "/d/second.csv",
      columnTypes: [{ name: "qty", readAs: "int64" }],
    });
  });

  it("syncs dialect.allStrings to columnTypesDefault when columnTypesTouched is true with empty columnTypes and zero matched columns", async () => {
    mocks.settings = {
      columnTypesDefault: "guessed",
      firstLightSeen: true,
      presetsVersion: 3,
      presets: [
        {
          id: "p1",
          name: "GuessedOnly",
          target: "parquet",
          options: { kind: "tabular", codec: "snappy", zstdLevel: 3, rowGroupSize: 122880 },
          columnTypesDefault: "guessed",
          columnSchema: { version: 1, columns: { absent_col: "int64" } },
        },
      ],
    };
    mocks.dialogPick = [["/d/orders.csv"]];
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Open files" }));
    await answerRead(csvInfo([["qty", "integer"], ["note", "string"]]));
    await waitFor(() => expect(document.querySelector(".data__typebtn")).not.toBeNull());

    fireEvent.click(screen.getByRole("button", { name: "Column types for every column" }));
    fireEvent.click(within(screen.getByRole("menu")).getAllByRole("menuitemradio")[0]);
    await answerRead(csvInfo([["qty", "string"], ["note", "string"]]));

    openPresetsPage();
    fireEvent.click(screen.getByRole("button", { name: "Apply GuessedOnly" }));

    await waitFor(() => expect(mocks.reads).toHaveLength(1));
    expect(mocks.reads[0].args).toMatchObject({
      path: "/d/orders.csv",
      dialect: { allStrings: false },
    });
    expect(document.querySelector(".endpanel [role='status']")!.textContent).toContain("absent_col");
  });
});
