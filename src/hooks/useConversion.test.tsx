import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
  targetsFor: vi.fn(),
  compressionWrapperRefused: vi.fn(),
  hasSupportedExtension: vi.fn(() => true),
  listenFailure: undefined as unknown,
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (
    event: string,
    handler: (event: { payload: unknown }) => void,
  ) => {
    mocks.listeners.set(event, handler);
    return mocks.listenFailure === undefined
      ? Promise.resolve(() => {})
      : Promise.reject(mocks.listenFailure);
  },
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: (handler: (event: { payload: unknown }) => void) => {
      mocks.listeners.set("drag-drop", handler);
      return Promise.resolve(() => {});
    },
  }),
}));
vi.mock("../formats", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../formats")>()),
  compressionWrapperRefused: mocks.compressionWrapperRefused,
  hasSupportedExtension: mocks.hasSupportedExtension,
  targetsFor: mocks.targetsFor,
}));

import { errorBody, errorTitle, makeTranslator } from "../i18n";
import { NO_DIALECT } from "../state";
import type {
  DelimitedOutputArgs,
  DialectArgs,
  DesktopInspection,
} from "../ipc.generated";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { inspection } from "../testing/inspection";
import { deferred } from "../testing/deferred";

const documentInspection: DesktopInspection = inspection({
  format: "docx",
  family: "document",
  document: {
    sections: 1,
    paragraphs: 1,
    runs: 1,
    headings: 0,
    tables: 0,
    images: 0,
    hyperlinks: 0,
    headerParagraphs: 0,
    footerParagraphs: 0,
    characters: 4,
    textPreview: "Read",
    diagnostics: [],
  },
});

const pdfInspection: DesktopInspection = inspection({
  format: "pdf",
  family: "document",
  pdf: {
    pages: 2,
    positionedText: 3,
    tables: 0,
    images: 0,
    imageFallbackPages: 0,
    textPreview: "Two bounded pages.",
    diagnostics: [],
  },
});

const markdownInspection: DesktopInspection = inspection({
  format: "markdown",
  family: "document",
  document: {
    sections: 1,
    paragraphs: 2,
    runs: 3,
    headings: 1,
    tables: 0,
    images: 0,
    hyperlinks: 1,
    headerParagraphs: 0,
    footerParagraphs: 0,
    characters: 20,
    textPreview: "Markdown preview",
    diagnostics: [],
  },
});

const tabularInspection: DesktopInspection = inspection({
  rowCount: 10,
  statsScope: { source: "scan", rows: 10, complete: true },
});

function renderConversion(
  setTarget = vi.fn(),
  target = "parquet",
  rowGroupSize = "122880",
  delimited?: DelimitedOutputArgs,
) {
  const hook = renderHook(() =>
    useConversion({
      ...CONVERSION_ARGS,
      target,
      setTarget,
      rowGroupSize,
      delimited,
    }),
  );
  return { ...hook, setTarget };
}

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.listeners.clear();
  mocks.listenFailure = undefined;
  mocks.targetsFor.mockReset();
  mocks.targetsFor.mockReturnValue([]);
  mocks.compressionWrapperRefused.mockReset();
  mocks.compressionWrapperRefused.mockReturnValue(false);
  mocks.hasSupportedExtension.mockReset();
  mocks.hasSupportedExtension.mockReturnValue(true);
});

afterEach(cleanup);

describe("useConversion inspection-only inputs", () => {
  it("preserves the target and does not invoke conversion after inspection", async () => {
    mocks.invoke.mockResolvedValue(documentInspection);
    const { result, setTarget } = renderConversion();

    act(() => result.current.openPath("report.docx"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    expect(setTarget).not.toHaveBeenCalled();
    await act(async () => {
      await result.current.startConvert();
    });
    expect(mocks.invoke).toHaveBeenCalledTimes(1);
    expect(result.current.phase.name).toBe("ready");
  });
});

describe("useConversion refused compression wrappers", () => {
  it("reports the compression refusal without asking the engine to inspect", async () => {
    mocks.compressionWrapperRefused.mockReturnValue(true);
    const { result } = renderConversion();

    act(() => result.current.openPath("C:/data/source.parquet.gz"));
    await waitFor(() => expect(result.current.error).not.toBeNull());

    expect(result.current.error?.kind).toBe("unsupported-compressed-input");
    expect(result.current.error?.fields).toEqual({
      path: "source.parquet.gz",
    });
    expect(result.current.error?.message).toContain("source.parquet.gz");
    expect(result.current.error?.message).toContain("compression suffix");
    expect(result.current.phase.name).toBe("idle");
    expect(mocks.invoke).not.toHaveBeenCalled();
  });

  it("escapes bidirectional controls in the refusal message but not in its fields", async () => {
    mocks.compressionWrapperRefused.mockReturnValue(true);
    const { result } = renderConversion();

    act(() => result.current.openPath("C:/data/a\u202Eb.parquet.gz"));
    await waitFor(() => expect(result.current.error).not.toBeNull());

    expect(result.current.error?.message).toContain("a<U+202E>b.parquet.gz");
  });

  it("escapes bidirectional controls in the unsupported-extension message but not in its fields", async () => {
    mocks.hasSupportedExtension.mockReturnValue(false);
    const { result } = renderConversion();

    act(() => result.current.openPath("C:/data/a\u202Eb.xyz"));
    await waitFor(() => expect(result.current.error).not.toBeNull());

    expect(result.current.error?.kind).toBe("unsupported-input");
    expect(result.current.error?.message).toContain("a<U+202E>b.xyz");
    expect(result.current.error?.fields).toEqual({ name: "a\u202Eb.xyz", path: "C:/data/a\u202Eb.xyz" });
  });

  it("refuses a file only an add-on converts as missing-addon and other unread formats as before", async () => {
    mocks.hasSupportedExtension.mockReturnValue(false);
    const { result } = renderConversion();

    act(() => result.current.openPath("C:/data/photo.HEIC"));
    await waitFor(() => expect(result.current.error?.kind).toBe("missing-addon"));
    expect(result.current.error?.fields).toEqual({ name: "photo.HEIC", path: "C:/data/photo.HEIC", format: "HEIC" });
    expect(result.current.error?.message).toContain("iqleb addons");

    act(() => result.current.openPath("C:/data/photo.avif"));
    await waitFor(() => expect(result.current.error?.kind).toBe("unsupported-input"));
  });
});

describe("useConversion PDF progress and cancellation", () => {
  it("correlates progress and cancels only the active operation", async () => {
    let rejectConversion: (reason: unknown) => void = () => {};
    mocks.targetsFor.mockImplementation((format: string) =>
      format === "pdf" ? ["docx", "markdown"] : [],
    );
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "inspect_file") return Promise.resolve(pdfInspection);
      if (command === "convert_file") {
        return new Promise((_resolve, reject) => {
          rejectConversion = reject;
        });
      }
      if (command === "cancel_conversion") return Promise.resolve(true);
      throw new Error(`unexpected command: ${command}`);
    });

    const { result } = renderConversion(vi.fn(), "docx");
    act(() => result.current.openPath("report.pdf"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    let conversion: Promise<void> = Promise.resolve();
    act(() => {
      conversion = result.current.startConvert();
    });
    await waitFor(() => expect(result.current.phase.name).toBe("converting"));
    if (result.current.phase.name !== "converting") throw new Error("not converting");
    const operationId = result.current.phase.operationId;

    const convertCall = mocks.invoke.mock.calls.find(
      ([command]) => command === "convert_file",
    );
    expect(convertCall?.[1]).toMatchObject({
      input: "report.pdf",
      to: "docx",
      operationId,
    });

    const progress = mocks.listeners.get("convert-progress");
    expect(progress).toBeDefined();
    act(() => {
      progress?.({
        payload: {
          operationId: "stale-operation",
          rows: 2,
          percent: 100,
          stage: "complete",
          completedPages: 2,
          totalPages: 2,
        },
      });
    });
    expect(result.current.phase).toMatchObject({ stage: "reading", rows: 0 });

    act(() => {
      progress?.({
        payload: {
          operationId,
          rows: 1,
          percent: 33.3,
          stage: "reflowing",
          completedPages: 1,
          totalPages: 2,
        },
      });
    });
    expect(result.current.phase).toMatchObject({
      stage: "reflowing",
      rows: 1,
      completedPages: 1,
      totalPages: 2,
    });

    await act(async () => {
      await result.current.cancelConversion();
    });
    expect(mocks.invoke).toHaveBeenCalledWith("cancel_conversion", {
      operationId,
    });
    expect(result.current.phase).toMatchObject({ cancelRequested: true });

    rejectConversion({ kind: "document-refused", message: "cancelled" });
    await act(async () => {
      await conversion;
    });
    expect(result.current.phase.name).toBe("ready");
    expect(result.current.error?.kind).toBe("document-refused");
  });
});

describe("useConversion Markdown-to-DOCX routing", () => {
  it("selects DOCX and sends the inspected Markdown through convert_file", async () => {
    mocks.targetsFor.mockImplementation((format: string) =>
      format === "markdown" ? ["docx"] : [],
    );
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "inspect_file") return Promise.resolve(markdownInspection);
      if (command === "convert_file") {
        return Promise.resolve({
          rows: 0,
          inputBytes: 32,
          outputBytes: 1024,
          outputPath: "notes.docx",
          document: {
            pages: null,
            fallbackPages: 0,
            fidelity: "markdown-semantic-editable",
            diagnostics: [],
          },
        });
      }
      throw new Error(`unexpected command: ${command}`);
    });

    const { result, setTarget } = renderConversion(vi.fn(), "docx");
    act(() => result.current.openPath("notes.markdown"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    expect(setTarget).toHaveBeenCalledWith("docx");

    await act(async () => {
      await result.current.startConvert();
    });
    expect(result.current.phase.name).toBe("done");
    const convertCall = mocks.invoke.mock.calls.find(
      ([command]) => command === "convert_file",
    );
    expect(convertCall?.[1]).toMatchObject({
      input: "notes.markdown",
      to: "docx",
    });
  });
});

describe("useConversion workbook whose first sheet is empty", () => {
  const emptyFirst: DesktopInspection = {
    ...documentInspection,
    format: "xlsx",
    family: "tabular",
    document: null,
    sheetNames: ["Sheet", "Data"],
    inspectedSheet: "Data",
    skippedEmptySheet: "Sheet",
  };

  it("opens on the sheet with data and converts that sheet by name", async () => {
    mocks.targetsFor.mockReturnValue(["csv"]);
    mocks.invoke.mockImplementation((command: string) =>
      Promise.resolve(command === "inspect_file" ? emptyFirst : { rows: 1, outputPath: "book-Data.csv" }),
    );
    const { result } = renderConversion(vi.fn(), "csv");

    act(() => result.current.openPath("book.xlsx"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    expect(result.current.phase).toMatchObject({ sheet: "Data" });

    await act(async () => {
      await result.current.startConvert();
    });
    const convertCall = mocks.invoke.mock.calls.find(([command]) => command === "convert_file");
    expect(convertCall?.[1]).toMatchObject({ input: "book.xlsx", sheet: "Data" });
  });

  it("keeps the default selection when no sheet was skipped", async () => {
    mocks.targetsFor.mockReturnValue(["csv"]);
    mocks.invoke.mockResolvedValue({ ...emptyFirst, skippedEmptySheet: null, inspectedSheet: "Sheet" });
    const { result } = renderConversion(vi.fn(), "csv");

    act(() => result.current.openPath("book.xlsx"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    expect(result.current.phase).toMatchObject({ sheet: null });
  });
});

describe("useConversion failed cancel", () => {
  it("keeps a rejected cancel visible while converting and clears it when the run succeeds", async () => {
    let resolveConversion: (outcome: unknown) => void = () => {};
    mocks.targetsFor.mockImplementation((format: string) =>
      format === "csv" ? ["parquet"] : [],
    );
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "inspect_file") return Promise.resolve(tabularInspection);
      if (command === "convert_file") {
        return new Promise((resolve) => {
          resolveConversion = resolve;
        });
      }
      if (command === "cancel_conversion") {
        return Promise.reject({
          kind: "operation-in-progress",
          message: "Another conversion is already running.",
          fields: {},
        });
      }
      throw new Error(`unexpected command: ${command}`);
    });

    const { result } = renderConversion(vi.fn(), "parquet");
    act(() => result.current.openPath("orders.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    let conversion: Promise<void> = Promise.resolve();
    act(() => {
      conversion = result.current.startConvert();
    });
    await waitFor(() => expect(result.current.phase.name).toBe("converting"));

    await act(async () => {
      await result.current.cancelConversion();
    });
    expect(result.current.error?.kind).toBe("operation-in-progress");
    expect(result.current.phase).toMatchObject({ name: "converting", cancelRequested: false });

    resolveConversion({ rows: 2, inputBytes: 100, outputBytes: 50, outputPath: "orders.parquet" });
    await act(async () => {
      await conversion;
    });
    expect(result.current.phase.name).toBe("done");
    expect(result.current.error).toBeNull();
  });
});

describe("useConversion row-group size routing", () => {
  it("forwards the selected rowGroupSize to convert_file", async () => {
    mocks.targetsFor.mockImplementation((format: string) =>
      format === "csv" ? ["parquet"] : [],
    );
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "inspect_file") return Promise.resolve(tabularInspection);
      if (command === "convert_file") {
        return Promise.resolve({
          rows: 10,
          inputBytes: 100,
          outputBytes: 1000,
          outputPath: "data.parquet",
          document: null,
        });
      }
      throw new Error(`unexpected command: ${command}`);
    });

    const { result } = renderConversion(vi.fn(), "parquet", "65536");
    act(() => result.current.openPath("data.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    await act(async () => {
      await result.current.startConvert();
    });
    expect(result.current.phase.name).toBe("done");
    const convertCall = mocks.invoke.mock.calls.find(
      ([command]) => command === "convert_file",
    );
    expect(convertCall?.[1]).toMatchObject({
      rowGroupSize: 65536,
    });
  });
});

describe("useConversion fixed-width layout", () => {
  it.each(["C:/data/ledger.fwf", "C:/data/LEDGER.DAT"])("asks for the layout of %s before reading it", (path) => {
    const { result } = renderConversion();
    act(() => result.current.openPath(path));
    expect(result.current.phase).toEqual({ name: "unread", path, sheet: null, firstRead: "proposes" });
    expect(result.current.textOptionsOpen).toBe(true);
    expect(result.current.error).toBeNull();
    expect(mocks.invoke.mock.calls.filter(([command]) => command === "inspect_file")).toHaveLength(0);
  });

  it("reads the file with the layout once one is given", async () => {
    mocks.targetsFor.mockReturnValue(["parquet"]);
    mocks.invoke.mockResolvedValue({ ...documentInspection, format: "fwf" });
    const { result } = renderConversion();
    act(() => result.current.openPath("C:/data/ledger.fwf"));
    act(() => result.current.applyDialect({ ...NO_DIALECT, fixedWidths: "10,5,8" }));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    expect(mocks.invoke.mock.calls[0][1]).toMatchObject({
      dialect: { fixedWidths: "10,5,8", delimiter: null },
    });
  });

  it("keeps the .fwf file unread when the layout is refused", async () => {
    mocks.invoke.mockRejectedValue({
      kind: "invalid-fixed-widths",
      message: "bad",
      fields: { given: "10,x", reason: "not-a-number", item: "x", limit: "1048576" },
    });
    const { result } = renderConversion();
    act(() => result.current.openPath("C:/data/ledger.fwf"));
    act(() => result.current.applyDialect({ ...NO_DIALECT, fixedWidths: "10,x" }));
    await waitFor(() => expect(result.current.error?.kind).toBe("invalid-fixed-widths"));
    expect(result.current.phase).toMatchObject({ name: "unread", path: "C:/data/ledger.fwf" });
  });

  it("sends the layout for a .txt file without prompting first", async () => {
    mocks.invoke.mockResolvedValue({ ...documentInspection, format: "txt" });
    const { result } = renderConversion();
    act(() => result.current.openPath("C:/data/ledger.txt"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    mocks.invoke.mockClear();
    act(() => result.current.applyDialect({ ...NO_DIALECT, fixedWidths: "1-10,11-15" }));
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalled());
    expect(mocks.invoke.mock.calls[0][1]).toMatchObject({ dialect: { fixedWidths: "1-10,11-15" } });
  });
});

describe("useConversion saved column types default", () => {
  type Saved = { columnTypesDefault: "byTarget" | "guessed" | "text"; settingsLoaded: boolean; target?: string };
  function renderSaved(initial: Saved) {
    return renderHook(
      (props: Saved) =>
        useConversion({
          ...CONVERSION_ARGS,
          target: "parquet",
          setTarget: vi.fn(),
          ...props,
        }),
      { initialProps: initial },
    );
  }

  const inspectCalls = () => mocks.invoke.mock.calls.filter(([c]) => c === "inspect_file");
  const lastInspect = () => inspectCalls().at(-1)![1];

  it("inspects a new file as text and shows it in the dialect", async () => {
    mocks.invoke.mockResolvedValue(tabularInspection);
    const { result } = renderSaved({ columnTypesDefault: "text", settingsLoaded: true });

    act(() => result.current.openPath("ids.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    expect(result.current.dialect).toEqual({ ...NO_DIALECT, allStrings: true });
    expect(result.current.columnTypesTouched).toBe(false);
    expect(inspectCalls()).toHaveLength(1);
    expect(inspectCalls()[0][1]).toMatchObject({ dialect: { allStrings: true } });
  });

  it("guesses types when the saved default says so", async () => {
    mocks.invoke.mockResolvedValue(tabularInspection);
    const { result } = renderSaved({ columnTypesDefault: "guessed", settingsLoaded: true, target: "csv" });

    act(() => result.current.openPath("ids.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    expect(result.current.dialect).toEqual(NO_DIALECT);
    expect(inspectCalls()).toHaveLength(1);
    expect(inspectCalls()[0][1]).toMatchObject({ dialect: { allStrings: false } });
  });

  it.each([
    ["parquet", false],
    ["xlsx", false],
    ["csv", true],
    ["tsv", true],
    ["psv", true],
    ["delimited-text", true],
  ])("follows the target by default: %s reads every column as text %s", async (target, allStrings) => {
    mocks.invoke.mockResolvedValue(tabularInspection);
    const { result } = renderSaved({ columnTypesDefault: "byTarget", settingsLoaded: true, target });

    act(() => result.current.openPath("ids.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    expect(result.current.dialect.allStrings).toBe(allStrings);
    expect(inspectCalls()).toHaveLength(1);
    expect(inspectCalls()[0][1]).toMatchObject({ dialect: { allStrings } });
  });

  it("reads a file that guesses nothing without the option, whatever the default", async () => {
    mocks.invoke.mockResolvedValue({ ...tabularInspection, format: "parquet" });
    const { result } = renderSaved({ columnTypesDefault: "text", settingsLoaded: true });

    act(() => result.current.openPath("ids.parquet"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    expect(result.current.dialect.allStrings).toBe(false);
    expect(inspectCalls()).toHaveLength(1);
  });

  it("re-reads an untouched file when the target changes, so the box and the request agree", async () => {
    mocks.invoke.mockResolvedValue(tabularInspection);
    const { result, rerender } = renderSaved({ columnTypesDefault: "byTarget", settingsLoaded: true, target: "parquet" });

    act(() => result.current.openPath("a.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    rerender({ columnTypesDefault: "byTarget", settingsLoaded: true, target: "csv" });
    await waitFor(() => expect(inspectCalls()).toHaveLength(2));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    expect(result.current.dialect.allStrings).toBe(true);
    expect(lastInspect()).toMatchObject({ dialect: { allStrings: true } });
    expect(result.current.columnTypesTouched).toBe(false);

    rerender({ columnTypesDefault: "byTarget", settingsLoaded: true, target: "parquet" });
    await waitFor(() => expect(inspectCalls()).toHaveLength(3));
    expect(lastInspect()).toMatchObject({ dialect: { allStrings: false } });
  });

  it("pins the choice once the box is touched, and frees it for the next file", async () => {
    mocks.invoke.mockResolvedValue(tabularInspection);
    const { result, rerender } = renderSaved({ columnTypesDefault: "byTarget", settingsLoaded: true, target: "parquet" });

    act(() => result.current.openPath("a.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    act(() => result.current.applyDialect({ ...result.current.dialect, allStrings: true }));
    await waitFor(() => expect(inspectCalls()).toHaveLength(2));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    expect(result.current.columnTypesTouched).toBe(true);

    rerender({ columnTypesDefault: "guessed", settingsLoaded: true, target: "xlsx" });
    expect(result.current.dialect.allStrings).toBe(true);
    expect(inspectCalls()).toHaveLength(2);

    act(() => result.current.openPath("b.csv"));
    await waitFor(() => expect(inspectCalls()).toHaveLength(3));
    expect(lastInspect()).toMatchObject({ dialect: { allStrings: false } });
    expect(result.current.columnTypesTouched).toBe(false);
  });

  it("does not count another text option as touching the box", async () => {
    mocks.invoke.mockResolvedValue(tabularInspection);
    const { result, rerender } = renderSaved({ columnTypesDefault: "byTarget", settingsLoaded: true, target: "parquet" });

    act(() => result.current.openPath("a.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    act(() => result.current.applyDialect({ ...result.current.dialect, delimiter: ";" }));
    await waitFor(() => expect(inspectCalls()).toHaveLength(2));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    expect(result.current.columnTypesTouched).toBe(false);

    rerender({ columnTypesDefault: "byTarget", settingsLoaded: true, target: "tsv" });
    await waitFor(() => expect(inspectCalls()).toHaveLength(3));
    expect(lastInspect()).toMatchObject({ dialect: { allStrings: true, delimiter: ";" } });
  });

  it("re-reads an untouched open file when the saved default changes", async () => {
    mocks.invoke.mockResolvedValue(tabularInspection);
    const { result, rerender } = renderSaved({ columnTypesDefault: "text", settingsLoaded: true });

    act(() => result.current.openPath("a.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    rerender({ columnTypesDefault: "guessed", settingsLoaded: true });
    await waitFor(() => expect(inspectCalls()).toHaveLength(2));

    expect(result.current.dialect.allStrings).toBe(false);
    expect(lastInspect()).toMatchObject({ dialect: { allStrings: false } });

    act(() => result.current.reset());
    expect(result.current.dialect).toEqual(NO_DIALECT);
  });

  it("reads the file again as text and then converts it, for a refusal that text fixes", async () => {
    mocks.targetsFor.mockReturnValue(["xlsx"]);
    mocks.invoke.mockImplementation((command: string) =>
      Promise.resolve(command === "inspect_file" ? tabularInspection : { outputPath: "a.xlsx", rows: 10, warnings: [] }),
    );
    const { result } = renderSaved({ columnTypesDefault: "guessed", settingsLoaded: true, target: "xlsx" });

    act(() => result.current.openPath("a.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    act(() => result.current.convertAsText());
    await waitFor(() => expect(mocks.invoke.mock.calls.some(([c]) => c === "convert_file")).toBe(true));

    const commands = mocks.invoke.mock.calls.map(([c]) => c);
    expect(commands.slice(0, 3)).toEqual(["inspect_file", "inspect_file", "convert_file"]);
    expect(mocks.invoke.mock.calls[1][1]).toMatchObject({ dialect: { allStrings: true } });
    expect(mocks.invoke.mock.calls[2][1]).toMatchObject({ dialect: { allStrings: true } });
    expect(result.current.columnTypesTouched).toBe(true);
  });

  it("does nothing when asked to convert as text with no file ready", () => {
    mocks.targetsFor.mockReturnValue(["xlsx"]);
    const { result } = renderSaved({ columnTypesDefault: "guessed", settingsLoaded: true, target: "xlsx" });

    act(() => result.current.convertAsText());

    expect(result.current.phase.name).toBe("idle");
    expect(result.current.columnTypesTouched).toBe(false);
    expect(result.current.dialect.allStrings).toBe(false);
    expect(mocks.invoke).not.toHaveBeenCalled();
  });

  it("drops the pending conversion when the re-read as text fails", async () => {
    mocks.targetsFor.mockReturnValue(["xlsx"]);
    let fail = false;
    mocks.invoke.mockImplementation((command: string) =>
      command === "inspect_file" && fail
        ? Promise.reject({ kind: "invalid-data", message: "boom", fields: {} })
        : Promise.resolve(command === "inspect_file" ? tabularInspection : { outputPath: "a.xlsx", rows: 10, warnings: [] }),
    );
    const { result } = renderSaved({ columnTypesDefault: "guessed", settingsLoaded: true, target: "xlsx" });

    act(() => result.current.openPath("a.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    fail = true;
    act(() => result.current.convertAsText());
    await waitFor(() => expect(result.current.phase.name).toBe("unread"));
    fail = false;
    act(() => result.current.applyDialect({ ...result.current.dialect, delimiter: ";" }));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    await act(() => new Promise((resolve) => setTimeout(resolve, 20)));

    expect(mocks.invoke.mock.calls.some(([c]) => c === "convert_file")).toBe(false);
  });

  it("applies the default on reset", async () => {
    mocks.invoke.mockResolvedValue(tabularInspection);
    const { result } = renderSaved({ columnTypesDefault: "text", settingsLoaded: true });

    act(() => result.current.openPath("a.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    act(() => result.current.applyDialect({ ...result.current.dialect, allStrings: false }));
    act(() => result.current.reset());

    expect(result.current.dialect.allStrings).toBe(true);
  });

  it("waits for settings to load before inspecting, so the first file is not read as Auto", async () => {
    mocks.invoke.mockResolvedValue(tabularInspection);
    const { result, rerender } = renderSaved({ columnTypesDefault: "guessed", settingsLoaded: false });

    act(() => result.current.openPath("early.csv"));
    expect(inspectCalls()).toHaveLength(0);
    expect(result.current.phase.name).toBe("idle");

    rerender({ columnTypesDefault: "text", settingsLoaded: true });
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    expect(inspectCalls()).toHaveLength(1);
    expect(inspectCalls()[0][1]).toMatchObject({ dialect: { allStrings: true } });
  });
});

const workbookInspection: DesktopInspection = {
  ...tabularInspection,
  format: "xlsx",
  sheetNames: ["North", "South"],
};

const animationInspection: DesktopInspection = {
  ...tabularInspection,
  format: "gif",
  family: "image",
  rowCount: null,
  image: { width: 8, height: 8, colorType: "RGBA8", frames: 2 },
};

const deckInspection: DesktopInspection = {
  ...tabularInspection,
  format: "pptx",
  family: "presentation",
  rowCount: null,
  presentation: { slides: 3 } as DesktopInspection["presentation"],
};

const collectionInspection: DesktopInspection = {
  ...tabularInspection,
  format: "ttc",
  family: "font",
  rowCount: null,
  font: { members: 3 } as DesktopInspection["font"],
};

const fanOuts = [
  {
    phase: "sheets",
    path: "C:/data/book.xlsx",
    info: workbookInspection,
    target: "parquet",
    command: "convert_sheets",
    convertAll: "setAllSheets",
    part: "North",
  },
  {
    phase: "frames",
    path: "C:/data/anim.gif",
    info: animationInspection,
    target: "png",
    command: "convert_frames",
    convertAll: "setAllFrames",
    part: "1",
  },
  {
    phase: "frames",
    path: "C:/data/deck.pptx",
    info: deckInspection,
    target: "png",
    command: "convert_slides",
    convertAll: "setAllFrames",
    part: "001",
  },
  {
    phase: "frames",
    path: "C:/data/family.ttc",
    info: collectionInspection,
    target: "woff2",
    command: "convert_members",
    convertAll: "setAllFrames",
    part: "001",
  },
] as const;

function drop(path: string) {
  act(() => mocks.listeners.get("drag-drop")!({ payload: { type: "drop", paths: [path] } }));
}

function inspectCalls() {
  return mocks.invoke.mock.calls.filter(([command]) => command === "inspect_file");
}

async function startFanOut(run: (typeof fanOuts)[number]) {
  let resolveRun: (results: unknown) => void = () => {};
  let rejectRun: (reason: unknown) => void = () => {};
  mocks.targetsFor.mockReturnValue([run.target]);
  mocks.invoke.mockImplementation((command: string) => {
    if (command === "inspect_file") return Promise.resolve(run.info);
    if (command === "cancel_conversion") return Promise.resolve(true);
    if (command === run.command) {
      return new Promise((resolve, reject) => {
        resolveRun = resolve;
        rejectRun = reject;
      });
    }
    throw new Error(`unexpected command: ${command}`);
  });

  const { result } = renderConversion(vi.fn(), run.target);
  act(() => result.current.openPath(run.path));
  await waitFor(() => expect(result.current.phase.name).toBe("ready"));
  act(() => result.current[run.convertAll](true));

  let conversion: Promise<void> = Promise.resolve();
  act(() => {
    conversion = result.current.startConvert();
  });
  await waitFor(() => expect(result.current.phase.name).toBe(run.phase));
  return { result, conversion, resolveRun, rejectRun };
}

describe("useConversion coalesces batch-file-done events", () => {
  it("renders a burst of events as the first event plus one batched update", async () => {
    const run = fanOuts[0];
    const { result } = await startFanOut(run);
    vi.useFakeTimers();
    try {
      const outcomes = [0, 1, 2, 3].map((index) => ({
        index,
        input: `${run.part}-${index}`,
        ok: true,
        outputPath: `C:/data/${index}.out`,
      }));
      for (const outcome of outcomes) {
        act(() => mocks.listeners.get("batch-file-done")!({ payload: outcome }));
      }
      expect(result.current.phase).toMatchObject({ results: [outcomes[0]] });
      act(() => {
        vi.advanceTimersByTime(1000);
      });
      expect(result.current.phase).toMatchObject({ results: outcomes });
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("late batch-file-done flush does not cross into the next operation", () => {
  const outcome = (input: string, ok: boolean) => ({
    index: 0,
    input,
    ok,
    ...(ok
      ? { outputPath: `${input}.out` }
      : { error: { kind: "read-failed", message: "boom", fields: {} } }),
  });

  const emit = (payload: unknown) =>
    act(() => mocks.listeners.get("batch-file-done")!({ payload }));

  beforeEach(() => vi.useFakeTimers({ shouldAdvanceTime: true }));
  afterEach(() => vi.useRealTimers());

  for (const run of fanOuts.slice(0, 2)) {
    it(`a flush after all-${run.phase} finished does not append to its results`, async () => {
      const { result, resolveRun } = await startFanOut(run);
      const outcomes = [outcome(run.part, true), outcome(`${run.part}-2`, true)];
      emit(outcomes[0]);
      emit(outcomes[1]);
      await act(async () => {
        resolveRun(outcomes);
      });
      expect(result.current.phase).toMatchObject({ name: run.phase, finished: true });
      act(() => {
        vi.advanceTimersByTime(300);
      });
      expect(result.current.phase).toMatchObject({ results: outcomes });
    });

    it(`a new all-${run.phase} run ignores the previous run's queued outcomes`, async () => {
      const { result, resolveRun } = await startFanOut(run);
      emit(outcome(run.part, true));
      emit(outcome(`${run.part}-2`, true));
      await act(async () => {
        resolveRun([outcome(run.part, true), outcome(`${run.part}-2`, true)]);
      });
      act(() => result.current.reset());
      act(() => result.current.openPath(run.path));
      await vi.waitFor(() => expect(result.current.phase.name).toBe("ready"));
      act(() => result.current[run.convertAll](true));
      act(() => {
        void result.current.startConvert();
      });
      expect(result.current.phase).toMatchObject({ name: run.phase, finished: false });
      act(() => {
        vi.advanceTimersByTime(300);
      });
      expect(result.current.phase).toMatchObject({ results: [] });
    });
  }
});

describe.each([
  { run: fanOuts[2], kind: "slides", other: "convert_frames" },
  { run: fanOuts[3], kind: "members", other: "convert_slides" },
])("useConversion converts all $kind of one file", ({ run, kind, other }) => {
  async function openRun(command: string, answer: () => Promise<unknown>) {
    mocks.targetsFor.mockReturnValue([run.target]);
    mocks.invoke.mockImplementation((asked: string) => {
      if (asked === "inspect_file") return Promise.resolve(run.info);
      if (asked === command) return answer();
      throw new Error(`unexpected command: ${asked}`);
    });
    const { result } = renderConversion(vi.fn(), run.target);
    act(() => result.current.openPath(run.path));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    return result;
  }
  const asked = (name: string) => mocks.invoke.mock.calls.find(([command]) => command === name);

  it("names them with the backend's zero-padded labels and sends the keep-partial choice", async () => {
    const result = await openRun(run.command, () => new Promise(() => {}));
    act(() => {
      result.current.setAllFrames(true);
      result.current.setKeepPartial(true);
    });
    act(() => {
      void result.current.startConvert();
    });
    await waitFor(() => expect(result.current.phase.name).toBe("frames"));
    expect(result.current.phase).toMatchObject({ [kind]: true, frames: ["001", "002", "003"] });
    expect(asked(run.command)?.[1]).toMatchObject({ input: run.path, to: run.target, keepPartial: true });
    expect(asked(other)).toBeUndefined();
  });

  it("converts one through convert_file when the control is off", async () => {
    const result = await openRun("convert_file", () => Promise.resolve({ outputPath: `C:/data/out.${run.target}` }));
    await act(async () => {
      await result.current.startConvert();
    });
    expect(asked(run.command)).toBeUndefined();
    expect(asked("convert_file")).toBeDefined();
  });
});

describe("useConversion drops during an all-sheets or all-frames run", () => {
  for (const run of fanOuts) {
    it(`ignores a drop while all ${run.phase} convert, then shows their results`, async () => {
      const { result, conversion, resolveRun } = await startFanOut(run);

      drop("C:/data/other.csv");
      expect(result.current.phase).toMatchObject({
        name: run.phase,
        path: run.path,
        finished: false,
      });
      expect(inspectCalls()).toHaveLength(1);

      const outcome = {
        index: 0,
        input: run.part,
        ok: true,
        outputPath: `C:/data/${run.part}.out`,
      };
      act(() => mocks.listeners.get("batch-file-done")!({ payload: outcome }));
      expect(result.current.phase).toMatchObject({ results: [outcome] });

      await act(async () => {
        resolveRun([outcome]);
        await conversion;
      });
      expect(result.current.phase).toMatchObject({
        name: run.phase,
        path: run.path,
        finished: true,
        results: [outcome],
      });
    });

    it(`cancels a running all-${run.phase} queue by the operation id it started with`, async () => {
      const { result, conversion, resolveRun } = await startFanOut(run);
      const started = mocks.invoke.mock.calls.find(([command]) => command === run.command);
      const operationId = started?.[1].operationId;
      expect(typeof operationId).toBe("string");

      await act(async () => {
        await result.current.cancelQueue();
      });
      expect(mocks.invoke).toHaveBeenCalledWith("cancel_conversion", { operationId });
      expect(result.current.phase).toMatchObject({ name: run.phase, cancelRequested: true });

      await act(async () => {
        await result.current.cancelQueue();
      });
      expect(mocks.invoke.mock.calls.filter(([c]) => c === "cancel_conversion")).toHaveLength(1);

      await act(async () => {
        resolveRun([]);
        await conversion;
      });
      expect(result.current.phase).toMatchObject({ name: run.phase, finished: true });
    });

    it(`returns a failed all-${run.phase} run to its own file after ignoring a drop`, async () => {
      const { result, conversion, rejectRun } = await startFanOut(run);

      drop("C:/data/other.csv");
      expect(result.current.phase).toMatchObject({ name: run.phase, path: run.path });

      await act(async () => {
        rejectRun({ kind: "read-failed", message: "boom", fields: {} });
        await conversion;
      });
      expect(result.current.phase).toMatchObject({ name: "ready", path: run.path });
      expect(result.current.error?.kind).toBe("read-failed");
      expect(inspectCalls()).toHaveLength(1);
    });

    it(`opens a file dropped after all ${run.phase} finish`, async () => {
      const { result, conversion, resolveRun } = await startFanOut(run);
      await act(async () => {
        resolveRun([]);
        await conversion;
      });

      drop("C:/data/other.csv");
      await waitFor(() =>
        expect(result.current.phase).toMatchObject({ name: "ready", path: "C:/data/other.csv" }),
      );
      expect(inspectCalls()).toHaveLength(2);
    });
  }
});

describe("useConversion failed re-reads of the open file", () => {
  const unequalLengths = {
    kind: "read-failed",
    message: "Encountered unequal lengths between records on CSV file.",
    fields: {},
  };
  const quoted: DesktopInspection = { ...tabularInspection, rowCount: 4 };

  async function rejectSemicolon() {
    mocks.targetsFor.mockReturnValue(["parquet"]);
    mocks.invoke.mockImplementation((command: string, args: { dialect: DialectArgs }) => {
      const { delimiter, quote } = args.dialect;
      if (delimiter === ";" && quote !== "'") return Promise.reject(unequalLengths);
      if (command === "inspect_file") {
        return Promise.resolve(delimiter === ";" ? quoted : tabularInspection);
      }
      throw new Error(`unexpected command: ${command}`);
    });
    const { result } = renderConversion();
    act(() => result.current.openPath("C:/data/notes.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    act(() => result.current.applyDialect({ ...NO_DIALECT, delimiter: ";" }));
    await waitFor(() => expect(result.current.error).not.toBeNull());
    return result;
  }

  it("shows the file as unread with the rejected Text options instead of the preview read with the old ones", async () => {
    const result = await rejectSemicolon();
    expect(result.current.phase).toEqual({
      name: "unread",
      path: "C:/data/notes.csv",
      sheet: null,
    });
    expect(result.current.error?.kind).toBe("read-failed");
    expect(result.current.dialect).toEqual({ ...NO_DIALECT, delimiter: ";" });

    await act(async () => {
      await result.current.startConvert();
    });
    expect(mocks.invoke.mock.calls.some(([command]) => command === "convert_file")).toBe(false);
  });

  it("keeps the preview when a sheet that can't be read fails, since the Text options are unchanged", async () => {
    mocks.targetsFor.mockReturnValue(["parquet"]);
    mocks.invoke.mockImplementation((_command: string, args: { sheet?: string }) =>
      args.sheet === "Bad"
        ? Promise.reject(unequalLengths)
        : Promise.resolve(tabularInspection),
    );
    const { result } = renderConversion();
    act(() => result.current.openPath("C:/data/notes.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    await act(async () => {
      await result.current.loadFile("C:/data/notes.csv", "Bad");
    });
    expect(result.current.phase).toMatchObject({ name: "ready", info: tabularInspection });
  });

  it("re-reads Text options that only read together, entered one field at a time", async () => {
    const result = await rejectSemicolon();

    act(() => result.current.applyDialect({ ...result.current.dialect, quote: "'" }));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", info: quoted }));
    expect(result.current.error).toBeNull();
    expect(inspectCalls().at(-1)?.[1]).toMatchObject({
      path: "C:/data/notes.csv",
      dialect: { delimiter: ";", quote: "'" },
    });
  });

  it("stays on the previous sheet when another sheet can't be read, and converts that sheet", async () => {
    const book: DesktopInspection = { ...workbookInspection, sheetNames: ["North", "South", "Chart1"] };
    const south: DesktopInspection = { ...book, rowCount: 3 };
    mocks.targetsFor.mockReturnValue(["parquet"]);
    mocks.invoke.mockImplementation((command: string, args: { sheet?: string }) => {
      if (command === "inspect_file") {
        return args.sheet === "Chart1"
          ? Promise.reject({ kind: "read-failed", message: "truncated sheet XML", fields: {} })
          : Promise.resolve(args.sheet === "South" ? south : book);
      }
      if (command === "convert_file") {
        return Promise.resolve({
          rows: 3,
          inputBytes: 100,
          outputBytes: 50,
          outputPath: "C:/data/book.parquet",
          document: null,
        });
      }
      throw new Error(`unexpected command: ${command}`);
    });

    const { result } = renderConversion();
    act(() => result.current.openPath("C:/data/book.xlsx"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    await act(async () => {
      await result.current.loadFile("C:/data/book.xlsx", "South");
    });
    await act(async () => {
      await result.current.loadFile("C:/data/book.xlsx", "Chart1");
    });

    expect(result.current.phase).toEqual({
      name: "ready",
      path: "C:/data/book.xlsx",
      info: south,
      sheet: "South",
    });
    expect(result.current.error?.kind).toBe("read-failed");
    await act(async () => {
      await result.current.startConvert();
    });
    const convertCall = mocks.invoke.mock.calls.find(([command]) => command === "convert_file");
    expect(convertCall?.[1]).toMatchObject({ input: "C:/data/book.xlsx", sheet: "South" });
  });

  for (const dropped of ["other.csv", "notes.csv"]) {
    it(`keeps notes.csv open when ${dropped} dropped over it can't be opened`, async () => {
      mocks.invoke.mockResolvedValueOnce(tabularInspection).mockRejectedValue(unequalLengths);
      const { result } = renderConversion();
      act(() => result.current.openPath("C:/data/notes.csv"));
      await waitFor(() => expect(result.current.phase.name).toBe("ready"));

      drop(`C:/data/${dropped}`);
      await waitFor(() => expect(result.current.notOpened).toMatchObject({ path: `C:/data/${dropped}`, error: unequalLengths }));
      expect(result.current.phase).toMatchObject({ name: "ready", path: "C:/data/notes.csv" });
    });
  }
});

describe("useConversion inspection request lifetime", () => {
  const readFailed = { kind: "read-failed", message: "unreadable", fields: {} };

  async function openCsv(...pending: Promise<DesktopInspection>[]) {
    mocks.targetsFor.mockReturnValue(["parquet"]);
    mocks.invoke.mockResolvedValueOnce(tabularInspection);
    for (const next of pending) mocks.invoke.mockReturnValueOnce(next);
    const hook = renderConversion();
    act(() => hook.result.current.openPath("C:/data/a.csv"));
    await waitFor(() => expect(hook.result.current.phase.name).toBe("ready"));
    return hook.result;
  }

  it("stays idle when a pending re-read resolves after reset", async () => {
    const reread = deferred<DesktopInspection>();
    const result = await openCsv(reread.promise);
    act(() => result.current.applyDialect({ ...NO_DIALECT, delimiter: ";" }));
    expect(result.current.phase.name).toBe("inspecting");
    act(() => result.current.reset());
    await act(async () => {
      reread.resolve(tabularInspection);
      await reread.promise;
    });
    expect(result.current.phase).toEqual({ name: "idle" });
  });

  it("stays idle and shows no error when a pending re-read rejects after reset", async () => {
    const reread = deferred<DesktopInspection>();
    const result = await openCsv(reread.promise);
    act(() => result.current.applyDialect({ ...NO_DIALECT, delimiter: ";" }));
    act(() => result.current.reset());
    await act(async () => {
      reread.reject(readFailed);
      await reread.promise.catch(() => undefined);
    });
    expect(result.current.phase).toEqual({ name: "idle" });
    expect(result.current.error).toBeNull();
  });

  it("drops a pending response when a new file is opened over it", async () => {
    const stale = deferred<DesktopInspection>();
    const fresh = deferred<DesktopInspection>();
    const result = await openCsv(stale.promise, fresh.promise);
    act(() => result.current.applyDialect({ ...NO_DIALECT, delimiter: ";" }));
    act(() => result.current.openPath("C:/data/b.csv"));
    await act(async () => {
      fresh.resolve(tabularInspection);
      await fresh.promise;
    });
    await act(async () => {
      stale.reject(readFailed);
      await stale.promise.catch(() => undefined);
    });
    expect(result.current.phase).toMatchObject({ name: "ready", path: "C:/data/b.csv" });
    expect(result.current.error).toBeNull();
  });

  it("keeps the newest sheet when an earlier sheet read resolves last", async () => {
    const first = deferred<DesktopInspection>();
    const second = deferred<DesktopInspection>();
    mocks.targetsFor.mockReturnValue(["parquet"]);
    mocks.invoke
      .mockResolvedValueOnce(workbookInspection)
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise);
    const { result } = renderConversion();
    act(() => result.current.openPath("C:/data/book.xlsx"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    let north!: Promise<void>;
    let south!: Promise<void>;
    act(() => {
      north = result.current.loadFile("C:/data/book.xlsx", "North");
    });
    act(() => {
      south = result.current.loadFile("C:/data/book.xlsx", "South");
    });
    await act(async () => {
      second.resolve(workbookInspection);
      await south;
    });
    expect(result.current.phase).toMatchObject({ name: "ready", sheet: "South" });
    await act(async () => {
      first.resolve(workbookInspection);
      await north;
    });
    expect(result.current.phase).toMatchObject({ name: "ready", sheet: "South" });
  });

  it("inspects the latest options when two dialect fields change during a re-read", async () => {
    const first = deferred<DesktopInspection>();
    const result = await openCsv(first.promise, Promise.resolve(tabularInspection));
    act(() => result.current.applyDialect({ ...NO_DIALECT, delimiter: ";" }));
    act(() => result.current.applyDialect({ ...NO_DIALECT, delimiter: ";", quote: "'" }));
    await act(async () => {
      first.resolve(tabularInspection);
      await first.promise;
    });
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    expect(inspectCalls().at(-1)?.[1]).toMatchObject({
      dialect: { delimiter: ";", quote: "'" },
    });
    expect(result.current.dialect).toEqual({ ...NO_DIALECT, delimiter: ";", quote: "'" });
  });

  it("shows the file as unread when the latest of two re-reads fails", async () => {
    const first = deferred<DesktopInspection>();
    const second = deferred<DesktopInspection>();
    const result = await openCsv(first.promise, second.promise);
    act(() => result.current.applyDialect({ ...NO_DIALECT, delimiter: ";" }));
    act(() => result.current.applyDialect({ ...NO_DIALECT, delimiter: ";", quote: "'" }));
    await act(async () => {
      second.reject(readFailed);
      await second.promise.catch(() => undefined);
    });
    expect(result.current.phase).toMatchObject({ name: "unread", path: "C:/data/a.csv" });
    expect(result.current.error?.kind).toBe("read-failed");
    await act(async () => {
      first.resolve(tabularInspection);
      await first.promise;
    });
    expect(result.current.phase).toMatchObject({ name: "unread", path: "C:/data/a.csv" });
  });
});

describe("useConversion drops over a dialog", () => {
  it("ignores a drag and a drop while a dialog is open", () => {
    const dialog = document.body.appendChild(document.createElement("dialog"));
    dialog.setAttribute("open", "");
    const { result } = renderConversion();
    act(() => mocks.listeners.get("drag-drop")!({ payload: { type: "enter", paths: [] } }));
    expect(result.current.dragging).toBe(false);
    drop("C:/data/notes.csv");
    expect(inspectCalls()).toHaveLength(0);
    expect(result.current.phase).toEqual({ name: "idle" });
    dialog.remove();
  });
});

describe("useConversion a folder named like a file", () => {
  const folderRefusal = {
    kind: "input-is-folder",
    message: "'sales.parquet' is a folder",
    fields: { path: "C:/data/sales.parquet" },
  };

  it("opens a dropped folder as a plan when inspect refuses it as a folder", async () => {
    mocks.invoke.mockImplementation((command: string) =>
      command === "plan_folder" ? Promise.resolve({ root: "C:/data/sales.parquet", files: [] }) : Promise.reject(folderRefusal),
    );
    const { result } = renderConversion();

    drop("C:/data/sales.parquet");

    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    expect(result.current.phase).toMatchObject({ root: "C:/data/sales.parquet" });
    expect(result.current.error).toBeNull();
    expect(inspectCalls()).toHaveLength(1);
  });

  it("shows the refusal when a folder is opened by path rather than dropped", async () => {
    mocks.invoke.mockRejectedValue(folderRefusal);
    const { result } = renderConversion();

    act(() => result.current.openPath("C:/data/sales.parquet"));

    await waitFor(() => expect(result.current.error?.kind).toBe("input-is-folder"));
    expect(result.current.phase).toEqual({ name: "idle" });
  });
});

describe("useConversion delimited output options", () => {
  const delimited: DelimitedOutputArgs = {
    delimiter: ";",
    header: false,
    lineEnding: "crlf",
  };
  const workbook: DesktopInspection = {
    ...documentInspection,
    format: "xlsx",
    family: "tabular",
    document: null,
    sheetNames: ["One", "Two"],
  };

  function payloads(command: string) {
    return mocks.invoke.mock.calls
      .filter(([c]) => c === command)
      .map(([, payload]) => payload);
  }

  function mockCommands() {
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "inspect_file") return Promise.resolve(workbook);
      if (command === "convert_file") {
        return Promise.resolve({
          rows: 1,
          inputBytes: 1,
          outputBytes: 1,
          outputPath: "book.txt",
          document: null,
        });
      }
      if (command === "convert_sheets") return Promise.resolve([]);
      throw new Error(`unexpected command: ${command}`);
    });
  }

  it("forwards the chosen delimited options to single and sheet invokes", async () => {
    mocks.targetsFor.mockReturnValue(["delimited-text"]);
    mockCommands();

    const single = renderConversion(vi.fn(), "delimited-text", "122880", delimited);
    act(() => single.result.current.openPath("book.xlsx"));
    await waitFor(() => expect(single.result.current.phase.name).toBe("ready"));
    await act(async () => {
      await single.result.current.startConvert();
    });
    act(() => single.result.current.openPath("book.xlsx"));
    await waitFor(() => expect(single.result.current.phase.name).toBe("ready"));
    act(() => single.result.current.setAllSheets(true));
    await act(async () => {
      await single.result.current.startConvert();
    });
    expect(payloads("convert_file")[0]).toMatchObject({ delimited });
    expect(payloads("convert_sheets")[0]).toMatchObject({ delimited });
  });
});

describe("useConversion rejections that are not an AppError", () => {
  const t = makeTranslator("en");

  it.each([
    ["a string", "invalid args `dialect` for command `inspect_file`", "invalid args `dialect` for command `inspect_file`"],
    ["an Error", new Error("webview gone"), "webview gone"],
    ["null", null, t("errorBodyUnknown")],
    ["an object without kind", { code: 7 }, t("errorBodyUnknown")],
  ])("shows the title and a non-empty body when inspect rejects with %s", async (_, rejection, body) => {
    mocks.invoke.mockRejectedValue(rejection);
    const { result } = renderConversion();

    act(() => result.current.openPath("data.csv"));
    await waitFor(() => expect(result.current.error).not.toBeNull());

    const error = result.current.error!;
    expect(errorTitle(t, error.kind)).toBe(t("errorInternal"));
    expect(errorBody(t, error)).toBe(body);
  });

  it("normalises what showError receives", async () => {
    const { result } = renderConversion();

    act(() => result.current.showError("dialog plugin failed"));

    expect(result.current.error).toEqual({ kind: "internal", message: "dialog plugin failed", fields: {} });
  });

  it("shows a failed event registration instead of leaving it unhandled", async () => {
    mocks.listenFailure = "listen denied";
    const { result } = renderConversion();

    await waitFor(() => expect(result.current.error?.message).toBe("listen denied"));
  });
});

describe("useConversion abandoned and superseded reads", () => {
  function deferInspections() {
    const pending: Array<(info: DesktopInspection) => void> = [];
    mocks.targetsFor.mockReturnValue(["parquet"]);
    mocks.invoke.mockImplementation((command: string) => {
      if (command !== "inspect_file") throw new Error(`unexpected command: ${command}`);
      return new Promise<DesktopInspection>((resolve) => pending.push(resolve));
    });
    return pending;
  }

  it("returns to idle on reset and ignores the late result of the abandoned read", async () => {
    const pending = deferInspections();
    const { result } = renderConversion();
    act(() => result.current.openPath("C:/mnt/stalled.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("inspecting"));

    act(() => result.current.reset());
    expect(result.current.phase).toEqual({ name: "idle" });

    await act(async () => pending[0](tabularInspection));
    expect(result.current.phase).toEqual({ name: "idle" });
  });

  it("lets a drop supersede the pending read and ignores the abandoned result", async () => {
    const pending = deferInspections();
    const { result } = renderConversion();
    act(() => result.current.openPath("C:/mnt/stalled.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("inspecting"));

    drop("C:/data/other.csv");
    await waitFor(() => expect(inspectCalls()).toHaveLength(2));
    expect(result.current.phase).toEqual({ name: "inspecting", path: "C:/data/other.csv" });

    await act(async () => pending[0](tabularInspection));
    expect(result.current.phase.name).toBe("inspecting");
    await act(async () => pending[1]({ ...tabularInspection, rowCount: 7 }));
    expect(result.current.phase).toMatchObject({ name: "ready", path: "C:/data/other.csv" });
  });
});

describe("useConversion refuses a fan-out above the output ceiling", () => {
  const names = (count: number) => Array.from({ length: count }, (_, i) => `S${i}`);
  const cases = [
    {
      label: "sheets",
      path: "C:/data/book.xlsx",
      target: "parquet",
      command: "convert_sheets",
      convertAll: "setAllSheets",
      unit: "sheet",
      info: (count: number) => ({ ...workbookInspection, sheetNames: names(count) }),
    },
    {
      label: "tables",
      path: "C:/data/data.sqlite",
      target: "parquet",
      command: "convert_sheets",
      convertAll: "setAllSheets",
      unit: "table",
      info: (count: number) => ({
        ...workbookInspection,
        format: "sqlite" as const,
        sheetNames: names(count),
      }),
    },
    {
      label: "frames",
      path: "C:/data/anim.gif",
      target: "png",
      command: "convert_frames",
      convertAll: "setAllFrames",
      unit: "frame",
      info: (count: number) => ({
        ...animationInspection,
        image: { ...animationInspection.image!, frames: count },
      }),
    },
  ] as const;

  for (const run of cases) {
    const open = async (count: number) => {
      mocks.targetsFor.mockReturnValue([run.target]);
      mocks.invoke.mockImplementation((command: string) => {
        if (command === "inspect_file") return Promise.resolve(run.info(count));
        if (command === run.command) return Promise.resolve([]);
        throw new Error(`unexpected command: ${command}`);
      });
      const { result } = renderConversion(vi.fn(), run.target);
      act(() => result.current.openPath(run.path));
      await waitFor(() => expect(result.current.phase.name).toBe("ready"));
      act(() => result.current[run.convertAll](true));
      await act(async () => {
        await result.current.startConvert();
      });
      return result;
    };

    it(`does not start all ${run.label} above 10,000 and shows the refusal in place`, async () => {
      const result = await open(10_001);
      expect(result.current.phase.name).toBe("ready");
      expect(result.current.error).toMatchObject({
        kind: "fanout-over-ceiling",
        fields: { count: "10001", ceiling: "10000", unit: run.unit },
      });
      expect(result.current.error?.message).toContain("10001");
      expect(
        mocks.invoke.mock.calls.filter(([command]) => command === run.command),
      ).toHaveLength(0);
    });

    it(`starts all ${run.label} at exactly 10,000`, async () => {
      const result = await open(10_000);
      expect(result.current.error).toBeNull();
      expect(
        mocks.invoke.mock.calls.filter(([command]) => command === run.command),
      ).toHaveLength(1);
    });
  }
});

describe("useConversion first read refused for a reason a Text option fixes", () => {
  const refusal = (kind: string, fields: Record<string, string> = {}) => ({
    kind,
    message: "ENGINE-ENGLISH-FALLBACK",
    fields,
  });
  const fixable: Array<[string, string, ReturnType<typeof refusal>, Partial<DialectArgs>]> = [
    [
      "not-utf8-delimited",
      "C:/data/latin1.csv",
      refusal("invalid-data", { detailTag: "not-utf8-delimited", byte: "0xE9", line: "2" }),
      { encoding: "windows-1252" },
    ],
    [
      "not-utf8 without a byte order mark",
      "C:/data/utf16.csv",
      refusal("invalid-data", { detailTag: "not-utf8", encoding: "utf-16le", byte: "0x00", line: "1" }),
      { encoding: "utf-16le" },
    ],
    ["duplicate-column", "C:/data/dup.csv", refusal("duplicate-column", { name: "a" }), { noHeader: true }],
    [
      "quoted-field-not-closed",
      "C:/data/open.tsv",
      refusal("invalid-data", { detailTag: "quoted-field-not-closed", line: "3" }),
      { quote: "'" },
    ],
    [
      "text-after-closing-quote",
      "C:/data/after.txt",
      refusal("invalid-data", { detailTag: "text-after-closing-quote", line: "3", closingLine: "3" }),
      { quote: "'" },
    ],
  ];
  const unfixable: Array<[string, string, ReturnType<typeof refusal>]> = [
    ["a read failure", "C:/data/a.csv", refusal("read-failed")],
    [
      "UTF-32 text",
      "C:/data/a.csv",
      refusal("invalid-data", { detailTag: "not-utf8", encoding: "utf-32le" }),
    ],
    ["a repeated column in a workbook", "C:/data/a.xlsx", refusal("duplicate-column", { name: "a" })],
    [
      "invalid UTF-8 in JSON",
      "C:/data/a.json",
      refusal("invalid-data", { detailTag: "not-utf8", encoding: "utf-16le" }),
    ],
  ];

  function refuseUntil(error: ReturnType<typeof refusal>, fixed: Partial<DialectArgs>) {
    mocks.targetsFor.mockReturnValue(["parquet"]);
    mocks.invoke.mockImplementation((command: string, args: { dialect: DialectArgs }) => {
      if (command !== "inspect_file") throw new Error(`unexpected command: ${command}`);
      const repaired = Object.entries(fixed).every(([key, value]) => args.dialect[key as keyof DialectArgs] === value);
      return repaired ? Promise.resolve(tabularInspection) : Promise.reject(error);
    });
  }

  it.each(fixable)("keeps the file open and unread after %s", async (_name, path, error, fixed) => {
    refuseUntil(error, fixed);
    const { result } = renderConversion();
    act(() => result.current.openPath(path));
    await waitFor(() => expect(result.current.phase.name).toBe("unread"));
    expect(result.current.phase).toEqual({ name: "unread", path, sheet: null, firstRead: "proposes" });
    expect(result.current.error).toMatchObject({ kind: error.kind });
    expect(result.current.textOptionsOpen).toBe(true);

    const next = { ...NO_DIALECT, ...fixed } as typeof NO_DIALECT;
    act(() => result.current.applyDialect(next));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    expect(result.current.phase).toMatchObject({ path, info: tabularInspection });
    expect(result.current.dialect).toEqual(next);
    expect(result.current.error).toBeNull();
    expect(result.current.textOptionsOpen).toBe(true);

    mocks.invoke.mockResolvedValue(tabularInspection);
    act(() => result.current.openPath("C:/data/next.csv"));
    await waitFor(() => expect(result.current.phase).toMatchObject({ name: "ready", path: "C:/data/next.csv" }));
    expect(result.current.textOptionsOpen).toBeNull();
  });

  it.each(unfixable)("returns to the empty screen after %s", async (_name, path, error) => {
    mocks.invoke.mockRejectedValue(error);
    const { result } = renderConversion();
    act(() => result.current.openPath(path));
    await waitFor(() => expect(result.current.error).not.toBeNull());
    expect(result.current.phase).toEqual({ name: "idle" });
  });

  it("shows a readable file as unread when a re-read with new Text options is refused", async () => {
    mocks.targetsFor.mockReturnValue(["parquet"]);
    mocks.invoke.mockImplementation((_command: string, args: { dialect: DialectArgs }) =>
      args.dialect.encoding === "utf-16le"
        ? Promise.reject(refusal("invalid-data", { detailTag: "not-utf8-delimited", byte: "0xE9", line: "2" }))
        : Promise.resolve(tabularInspection),
    );
    const { result } = renderConversion();
    act(() => result.current.openPath("C:/data/a.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    act(() => result.current.applyDialect({ ...NO_DIALECT, encoding: "utf-16le" }));
    await waitFor(() => expect(result.current.error).not.toBeNull());
    expect(result.current.phase).toEqual({ name: "unread", path: "C:/data/a.csv", sheet: null });
    expect(result.current.dialect).toEqual({ ...NO_DIALECT, encoding: "utf-16le" });
  });

  it("stays unread with the new error when the re-read is refused again", async () => {
    const first = refusal("invalid-data", { detailTag: "not-utf8-delimited", byte: "0xE9", line: "2" });
    const second = refusal("duplicate-column", { name: "a" });
    mocks.invoke.mockRejectedValueOnce(first).mockRejectedValueOnce(second);
    const { result } = renderConversion();
    act(() => result.current.openPath("C:/data/a.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("unread"));
    act(() => result.current.applyDialect({ ...NO_DIALECT, encoding: "windows-1252" }));
    await waitFor(() => expect(result.current.error).toMatchObject({ kind: "duplicate-column" }));
    expect(result.current.phase).toEqual({ name: "unread", path: "C:/data/a.csv", sheet: null, firstRead: "proposes" });
  });

  it("ignores the response of an earlier re-read that arrives after a newer one", async () => {
    const stale = deferred<DesktopInspection>();
    const fresh = deferred<DesktopInspection>();
    mocks.targetsFor.mockReturnValue(["parquet"]);
    mocks.invoke
      .mockRejectedValueOnce(refusal("duplicate-column", { name: "a" }))
      .mockReturnValueOnce(stale.promise)
      .mockReturnValueOnce(fresh.promise);
    const { result } = renderConversion();
    act(() => result.current.openPath("C:/data/a.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("unread"));
    act(() => result.current.applyDialect({ ...NO_DIALECT, delimiter: ";" }));
    act(() => result.current.applyDialect({ ...NO_DIALECT, noHeader: true }));
    await act(async () => {
      fresh.resolve(tabularInspection);
      await fresh.promise;
    });
    await act(async () => {
      stale.reject(refusal("duplicate-column", { name: "a" }));
      await stale.promise.catch(() => undefined);
    });
    expect(result.current.phase).toMatchObject({ name: "ready", path: "C:/data/a.csv" });
    expect(result.current.dialect.noHeader).toBe(true);
    expect(result.current.error).toBeNull();
  });
});

describe("useConversion audio targets", () => {
  const wavInspection: DesktopInspection = { ...markdownInspection, format: "wav", family: "audio", document: null };

  function renderAudio(target: string, setTarget = vi.fn()) {
    mocks.targetsFor.mockImplementation((format: string) => (format === "wav" ? ["wav", "aiff", "flac", "au"] : []));
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "inspect_file") return Promise.resolve(wavInspection);
      if (command === "convert_file") return Promise.resolve({ rows: 0, inputBytes: 1, outputBytes: 1, outputPath: "song.flac" });
      throw new Error(`unexpected command: ${command}`);
    });
    const hook = renderHook(() =>
      useConversion({
        ...CONVERSION_ARGS,
        target,
        setTarget,
        audio: { sampleRate: 48_000, channels: 1, flacLevel: 3, quality: "high", auEncoding: "mulaw" },
      }),
    );
    return { ...hook, setTarget };
  }

  it("moves a remembered same-format target to the first target that converts away", async () => {
    const { result, setTarget } = renderAudio("wav");
    act(() => result.current.openPath("song.wav"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    expect(setTarget).toHaveBeenCalledWith("aiff");
  });

  it("keeps a remembered target of another format and sends only its declared options", async () => {
    const { result, setTarget } = renderAudio("flac");
    act(() => result.current.openPath("song.wav"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    expect(setTarget).toHaveBeenCalledWith("flac");
    await act(async () => {
      await result.current.startConvert();
    });
    const convertCall = mocks.invoke.mock.calls.find(([command]) => command === "convert_file");
    expect(convertCall?.[1].audio).toEqual({ sampleRate: 48_000, channels: 1, flacLevel: 3, quality: null, auEncoding: null });
  });

  it("sends the AU encoding only to an AU target", async () => {
    const { result } = renderAudio("au");
    act(() => result.current.openPath("song.wav"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    await act(async () => {
      await result.current.startConvert();
    });
    const convertCall = mocks.invoke.mock.calls.find(([command]) => command === "convert_file");
    expect(convertCall?.[1].audio).toEqual({
      sampleRate: null,
      channels: null,
      flacLevel: null,
      quality: null,
      auEncoding: "mulaw",
    });
  });
});

describe("useConversion text options re-read", () => {
  it("re-reads the preview with a new encoding without converting, and converts with the same choice", async () => {
    mocks.targetsFor.mockImplementation((format: string) => (format === "csv" ? ["xlsx"] : []));
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "inspect_file") return Promise.resolve(tabularInspection);
      if (command === "convert_file") return new Promise(() => {});
      throw new Error(`unexpected command: ${command}`);
    });
    const commands = (name: string) => mocks.invoke.mock.calls.filter(([command]) => command === name);

    const { result } = renderConversion(vi.fn(), "xlsx");
    act(() => result.current.openPath("prices.csv"));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));
    act(() => result.current.applyDialect({ ...NO_DIALECT, encoding: "windows-1252" }));
    await waitFor(() => expect(commands("inspect_file")).toHaveLength(2));
    await waitFor(() => expect(result.current.phase.name).toBe("ready"));

    expect(commands("inspect_file")[1][1]).toMatchObject({ path: "prices.csv", dialect: { encoding: "windows-1252" } });
    expect(commands("convert_file")).toHaveLength(0);

    act(() => {
      void result.current.startConvert();
    });
    await waitFor(() => expect(commands("convert_file")).toHaveLength(1));

    expect(commands("convert_file")[0][1]).toMatchObject({ input: "prices.csv", dialect: { encoding: "windows-1252" } });
  });
});
