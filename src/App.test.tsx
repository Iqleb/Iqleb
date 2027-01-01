const mocks = vi.hoisted(() => ({
  useSettings: vi.fn(),
  useConversion: vi.fn(),
  openFileDialog: vi.fn(),
  history: [] as unknown[],
  historyLoaded: true,
  historyLoadFailed: false,
  forget: vi.fn(),
}));

vi.mock("./hooks/useSettings", () => ({ useSettings: mocks.useSettings }));
vi.mock("./hooks/useConversion", () => ({ useConversion: mocks.useConversion }));
vi.mock("./hooks/useHistory", () => ({
  useHistory: () => ({
    entries: mocks.history,
    loaded: mocks.historyLoaded,
    loadFailed: mocks.historyLoadFailed,
    clear: () => {},
    remove: mocks.forget,
  }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: mocks.openFileDialog }));

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import App from "./App";
import { errorBody, errorTitle, makeTranslator } from "./i18n";
import { DEFAULT_AUDIO_OPTIONS, NO_DIALECT } from "./state";
import { COMPRESSION_EXTENSIONS, INPUT_EXTENSIONS } from "./formats";
import type { useConversion } from "./hooks/useConversion";
import type { useSettings } from "./hooks/useSettings";
import type { DesktopInspection } from "./ipc.generated";
import { newConversion } from "./sessions/conversions";
import { ready as folderReady } from "./testing/folderPlan";
import { defaults } from "./testing/inspection";
import { heard } from "./testing/liveRegions";
import { historyEntry } from "./testing/sessionFixtures";

type ConversionResult = ReturnType<typeof useConversion>;
type SettingsResult = ReturnType<typeof useSettings>;

const t = makeTranslator("en");

const INFO: DesktopInspection = {
  format: "csv",
  family: "tabular",
  columns: [],
  rowCount: null,
  sample: [],
  sheetNames: [],
  looksNonTabular: false,
  suggestedDelimiter: null,
  notes: [],
  statsScope: { source: "scan", rows: 0, complete: true },
  fileBytes: null,
  noteDetails: [],
  previewBlocks: [],
  image: null,
  document: null,
  pdf: null,
};

function baseConversion(over: Partial<ConversionResult> = {}): ConversionResult {
  return {
    phase: { name: "idle" },
    error: null,
    notOpened: null,
    dismissNotOpened: vi.fn(),
    dismissError: vi.fn(),
    showError: vi.fn(),
    dragging: false,
    launchedEmpty: true,
    dragPaths: [],
    dialect: NO_DIALECT,
    planValues: defaults(),
    textOptionsOpen: null,
    allSheets: false,
    request: null,
    setAllSheets: vi.fn(),
    allFrames: false,
    setAllFrames: vi.fn(),
    keepPartial: false,
    setKeepPartial: vi.fn(),
    videoSelection: { videoStream: null, audioStream: null },
    setVideoSelection: vi.fn(),
    split: null,
    setSplit: vi.fn(),
    splitPlan: null,
    rowQuestion: null,
    rowAnswers: { onContinue: vi.fn(), onColumn: vi.fn(), onCancel: vi.fn() },
    loadFile: vi.fn(),
    readHtmlTables: vi.fn(),
    openPath: vi.fn(),
    applyDialect: vi.fn(),
    columnTypesTouched: false,
    columnTypes: [],
    guessedTypes: null,
    setColumnType: vi.fn(),
    applyColumnSchema: vi.fn(),
    setAllTypes: vi.fn(),
    guessTypes: vi.fn(async () => {}),
    convertAsText: vi.fn(),
    openFolder: vi.fn(),
    openSelection: vi.fn(),
    setKeep: vi.fn(),
    setOnePdf: vi.fn(),
    setEveryFrame: vi.fn(),
    chooseKind: vi.fn(),
    chooseFile: vi.fn(),
    chooseFiles: vi.fn(),
    convertPlan: vi.fn(),
    convertRest: vi.fn(),
    retryPlan: vi.fn(),
    saveRunIn: vi.fn(),
    chooseAnother: vi.fn(),
    changeAgain: vi.fn(),
    startConvert: vi.fn(),
    convertAgain: vi.fn(),
    convertPastAgain: vi.fn(),
    cancelConversion: vi.fn(),
    cancelQueue: vi.fn(),
    reset: vi.fn(),
    remove: vi.fn(() => null),
    conversions: [],
    selectedId: "c1",
    select: vi.fn(),
    openPast: vi.fn(),
    startNew: vi.fn(),
    waitFor: null,
    ...over,
  };
}

function baseSettings(over: Partial<SettingsResult> = {}): SettingsResult {
  return {
    whatsNewShown: false,
    markWhatsNewShown: vi.fn(),
    dismissWhatsNew: vi.fn(),
    shortcuts: {},
    setShortcut: vi.fn(),
    resetShortcuts: vi.fn(),
    removeRoute: vi.fn(),
    setRouteOnDrop: vi.fn(),
    lang: "en",
    setLang: vi.fn(),
    theme: "system",
    setTheme: vi.fn(),
    target: "parquet",
    setTarget: vi.fn(),
    codec: "snappy",
    setCodec: vi.fn(),
    zstdLevel: "22",
    setZstdLevel: vi.fn(),
    rowGroupSize: "122880",
    setRowGroupSize: vi.fn(),
    image: { quality: 90, lossless: false, stripMetadata: true },
    setImage: vi.fn(),
    pdf: { pageSize: "original", marginMm: 0, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const },
    setPdf: vi.fn(),
    audio: DEFAULT_AUDIO_OPTIONS,
    setAudio: vi.fn(),
    columnTypesDefault: "byTarget" as const,
    setColumnTypesDefault: vi.fn(),
    routes: {},
    rememberRoute: vi.fn(),
    rememberTargets: true,
    setRememberTargets: vi.fn(),
    saving: { saveTo: null, ifExists: "number", recentFolders: [] },
    setSaving: vi.fn(),
    propose: vi.fn(() => ""),
    betaNoticesSeen: [],
    markBetaSeen: vi.fn(),
    presets: [],
    presetsDropped: 0,
    presetsNewer: false,
    savePreset: vi.fn(),
    renamePreset: vi.fn(),
    deletePreset: vi.fn(),
    choosePreset: vi.fn(),
    keptAside: null,
    dismissKeptAside: vi.fn(),
    saveFailed: null,
    dismissSaveFailed: vi.fn(),
    firstLightSeen: true,
    markFirstLightSeen: vi.fn(),
    buildAgeDismissedFor: null,
    dismissBuildAge: vi.fn(),
    terminalOpen: false,
    setTerminalOpen: vi.fn(),
    islandWidths: { list: 240, panel: 380 },
    setIslandWidth: vi.fn(),
    loaded: true,
    ...over,
  };
}

const scrollIntoView = vi.fn();

beforeEach(() => {
  scrollIntoView.mockReset();
  Element.prototype.scrollIntoView = scrollIntoView;
  mocks.useSettings.mockReset();
  mocks.useConversion.mockReset();
  mocks.openFileDialog.mockReset();
  mocks.useSettings.mockReturnValue(baseSettings());
  mocks.useConversion.mockReturnValue(baseConversion());
});

afterEach(() => {
  cleanup();
  mocks.history = [];
  mocks.historyLoaded = true;
  mocks.historyLoadFailed = false;
  vi.unstubAllGlobals();
});

describe("App saved column types default", () => {
  it("hands the saved default and the load state to the conversion hook", () => {
    mocks.useSettings.mockReturnValue(baseSettings({ columnTypesDefault: "text", loaded: false }));

    render(<App />);

    expect(mocks.useConversion).toHaveBeenCalledWith(
      expect.objectContaining({ columnTypesDefault: "text", settingsLoaded: false }),
    );
  });
});

describe("App idle phase and file picking", () => {
  it("shows the start screen and forwards a single chosen file to openPath", async () => {
    const conversion = baseConversion();
    mocks.useConversion.mockReturnValue(conversion);
    mocks.openFileDialog.mockResolvedValue(["a.csv"]);

    render(<App />);
    expect(screen.getByText(t("startTitle"))).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: t("startOpenFiles") }));
    await waitFor(() => expect(conversion.openPath).toHaveBeenCalledWith("a.csv"));
    expect(conversion.openSelection).not.toHaveBeenCalled();
  });

  it("opens two or more chosen files as a plan instead", async () => {
    const conversion = baseConversion();
    mocks.useConversion.mockReturnValue(conversion);
    mocks.openFileDialog.mockResolvedValue(["a.csv", "b.csv"]);

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: t("startOpenFiles") }));

    await waitFor(() =>
      expect(conversion.openSelection).toHaveBeenCalledWith(["a.csv", "b.csv"]),
    );
    expect(conversion.openPath).not.toHaveBeenCalled();
  });

  it("does nothing when the dialog is cancelled", async () => {
    const conversion = baseConversion();
    mocks.useConversion.mockReturnValue(conversion);
    mocks.openFileDialog.mockResolvedValue(null);

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: t("startOpenFiles") }));

    await waitFor(() => expect(mocks.openFileDialog).toHaveBeenCalledOnce());
    expect(conversion.openPath).not.toHaveBeenCalled();
    expect(conversion.openSelection).not.toHaveBeenCalled();
  });

  it("routes a chosen .rtfd bundle directory to openPath instead of openFolder", async () => {
    const conversion = baseConversion();
    mocks.useConversion.mockReturnValue(conversion);
    mocks.openFileDialog.mockResolvedValue("/tmp/note.RTFD");

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: t("startOpenFolder") }));

    await waitFor(() => expect(conversion.openPath).toHaveBeenCalledWith("/tmp/note.RTFD"));
    expect(conversion.openFolder).not.toHaveBeenCalled();
  });

  it("routes a chosen .rtfd bundle directory with a trailing slash to openPath", async () => {
    const conversion = baseConversion();
    mocks.useConversion.mockReturnValue(conversion);
    mocks.openFileDialog.mockResolvedValue("/tmp/note.rtfd/");

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: t("startOpenFolder") }));

    await waitFor(() => expect(conversion.openPath).toHaveBeenCalledWith("/tmp/note.rtfd/"));
    expect(conversion.openFolder).not.toHaveBeenCalled();
  });

  it("does not bypass openFolder for a directory named .rtfd", async () => {
    const conversion = baseConversion();
    mocks.useConversion.mockReturnValue(conversion);
    mocks.openFileDialog.mockResolvedValue("/tmp/.rtfd");

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: t("startOpenFolder") }));

    await waitFor(() =>
      expect(conversion.openFolder).toHaveBeenCalledWith("/tmp/.rtfd", expect.any(Function)),
    );
    expect(conversion.openPath).not.toHaveBeenCalled();
  });
});

describe("App file dialog failure", () => {
  it("reports a rejected dialog through showError", async () => {
    const conversion = baseConversion();
    mocks.useConversion.mockReturnValue(conversion);
    mocks.openFileDialog.mockRejectedValue("dialog plugin failed");

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: t("startOpenFiles") }));

    await waitFor(() => expect(conversion.showError).toHaveBeenCalledWith("dialog plugin failed"));
  });
});

describe("App phase-to-panel wiring", () => {
  it("shows a reading message while inspecting", () => {
    mocks.useConversion.mockReturnValue(
      baseConversion({ phase: { name: "inspecting", path: "big/report.csv" } }),
    );
    render(<App />);
    expect(screen.getByText(t("reading", { name: "report.csv" })).getAttribute("role")).toBe("status");
  });

  it("offers Cancel while a new file is read and abandons the read", () => {
    const conversion = baseConversion({ phase: { name: "inspecting", path: "big/report.csv" } });
    mocks.useConversion.mockReturnValue(conversion);
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: t("cancel") }));
    expect(conversion.reset).toHaveBeenCalledOnce();
  });

  it("keeps FilePanel mounted while the open file is re-read", () => {
    const ready = { name: "ready" as const, path: "big/report.csv", info: INFO, sheet: null };
    mocks.useConversion.mockReturnValue(baseConversion({ phase: ready }));
    const { rerender } = render(<App />);
    const panel = document.querySelector(".panel");
    mocks.useConversion.mockReturnValue(
      baseConversion({ phase: { name: "inspecting", path: "big/report.csv" } }),
    );
    rerender(<App />);
    expect(document.querySelector(".panel")).toBe(panel);
    expect(document.querySelectorAll(".panel")).toHaveLength(1);
  });

  it("disables Convert and announces the read while the open file is re-read", () => {
    const ready = { name: "ready" as const, path: "big/report.csv", info: INFO, sheet: null };
    mocks.useConversion.mockReturnValue(baseConversion({ phase: ready }));
    const { rerender } = render(<App />);
    const convert = document.querySelector<HTMLButtonElement>('.bar [data-focus="file"]')!;
    expect(convert.getAttribute("aria-disabled")).toBeNull();
    mocks.useConversion.mockReturnValue(
      baseConversion({ phase: { name: "inspecting", path: "big/report.csv" } }),
    );
    rerender(<App />);
    expect(convert.getAttribute("aria-disabled")).toBe("true");
    expect(convert.getAttribute("aria-busy")).toBe("true");
    expect(screen.getByText(t("reading", { name: "report.csv" })).getAttribute("role")).toBe("status");
    mocks.useConversion.mockReturnValue(baseConversion({ phase: ready }));
    rerender(<App />);
    expect(convert.getAttribute("aria-disabled")).toBeNull();
    expect(convert.getAttribute("aria-busy")).toBeNull();
    expect(screen.queryByText(t("reading", { name: "report.csv" }))).toBeNull();
  });

  it("keeps one header tab stop when the re-read file has fewer columns", () => {
    const stats = { nullCount: 0, min: null, max: null, distinct: 1, distinctExact: true };
    const column = (name: string) => ({ name, type: "string" as const, stats });
    const wide = { ...INFO, columns: ["a", "b", "c", "d"].map(column), sample: [["1", "2", "3", "4"]] };
    const narrow = { ...INFO, columns: [column("a;b;c;d")], sample: [["1;2;3;4"]] };
    const ready = (info: DesktopInspection) => ({ name: "ready" as const, path: "big/report.csv", info, sheet: null });
    mocks.useConversion.mockReturnValue(baseConversion({ phase: ready(wide) }));
    const { rerender } = render(<App />);
    const first = document.querySelector<HTMLElement>(".data__col")!;
    first.focus();
    fireEvent.keyDown(first, { key: "End" });
    mocks.useConversion.mockReturnValue(
      baseConversion({ phase: { name: "inspecting", path: "big/report.csv" } }),
    );
    rerender(<App />);
    mocks.useConversion.mockReturnValue(baseConversion({ phase: ready(narrow) }));
    rerender(<App />);
    expect(document.querySelectorAll('.data__col[tabindex="0"]')).toHaveLength(1);
  });

  it("shows FilePanel for ready, converting, and done phases", () => {
    mocks.useConversion.mockReturnValue(
      baseConversion({ phase: { name: "ready", path: "report.csv", info: INFO, sheet: null } }),
    );
    const { rerender } = render(<App />);
    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("report.csv");
    expect(screen.queryByText(t("startTitle"))).toBeNull();

    mocks.useConversion.mockReturnValue(
      baseConversion({
        phase: {
          name: "converting",
          path: "report.csv",
          info: INFO,
          to: "parquet",
          rows: 10,
          percent: 50,
          operationId: "op-1",
          stage: null,
          completedPages: null,
          totalPages: null,
          cancelRequested: false,
        },
      }),
    );
    rerender(<App />);
    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("report.csv");
  });

  it("names a running conversion by the format it began with, whatever a preset chooses meanwhile", async () => {
    mocks.useSettings.mockReturnValue(baseSettings({ target: "json" }));
    mocks.useConversion.mockReturnValue(
      baseConversion({
        phase: {
          name: "converting",
          path: "/d/orders.csv",
          info: INFO,
          to: "parquet",
          rows: 10,
          percent: 50,
          operationId: "op-1",
          stage: null,
          completedPages: null,
          totalPages: null,
          cancelRequested: false,
        },
      }),
    );
    render(<App />);
    expect(screen.getByText("Converting to Parquet")).toBeTruthy();
    fireEvent.mouseEnter(document.querySelector("[data-status]")!);
    await waitFor(() => expect(document.querySelector(".tooltip")?.textContent).toBe("Converting orders.csv to Parquet"));
  });

  const RUN = { path: "/d/book.xlsx", info: INFO, saveTo: null, operationId: "op-1", cancelRequested: false };
  const written = { index: 0, input: "1", ok: true, outputPath: "/d/book-1.png" };
  const cancelled = { index: 1, input: "2", ok: false, error: { kind: "cancelled", message: "cancelled", fields: {} } };
  const broken = { index: 0, input: "1", ok: false, error: { kind: "read-failed", message: "boom", fields: {} } };

  it.each([
    ["every sheet", { name: "sheets", sheets: ["1", "2"] }, "sheetsSubtitle"],
    ["every frame", { name: "frames", frames: ["1", "2"] }, "framesSubtitle"],
    ["every slide", { name: "frames", slides: true, frames: ["1", "2"] }, "slidesSubtitle"],
    ["every member", { name: "frames", members: true, frames: ["1", "2"] }, "membersSubtitle"],
  ] as const)("keeps %s on the plan table and the action bar for the whole run", (_flow, flow, caption) => {
    const show = (over: object, placed = true) => {
      mocks.useConversion.mockReturnValue(baseConversion({ phase: { ...RUN, ...flow, finished: false, results: [], ...over } as unknown as ConversionResult["phase"] }));
      const { container } = render(<App />);
      expect(container.querySelector('[class*="batch-"], [class*="queue-"]')).toBeNull();
      expect(container.querySelectorAll(".panel > .plan__table tbody tr")).toHaveLength(2);
      expect(screen.queryByText(t(caption)) !== null).toBe(placed);
      const face = container.querySelector(".panel > .bar")?.getAttribute("data-face");
      cleanup();
      return face;
    };
    expect(show({})).toBe("converting");
    expect(show({ finished: true, results: [written, { ...written, index: 1, input: "2" }] })).toBe("done");
    expect(show({ finished: true, results: [written, cancelled] })).toBe("stopped");
    expect(show({ finished: true, results: [broken, { ...broken, index: 1, input: "2" }] }, false)).toBe("failed");
  });
});

describe("App error banner", () => {
  const revealError = { kind: "no-file-manager" as const, message: "No file manager", fields: {} };
  const listed = (name: "sheets" | "frames") =>
    ({ name, [name]: ["1"], path: "a", info: INFO, finished: true, results: [], operationId: null, cancelRequested: false }) as unknown as ConversionResult["phase"];

  it("scrolls the notice into view only as far as needed", () => {
    mocks.useConversion.mockReturnValue(baseConversion({ error: revealError }));

    const { container } = render(<App />);
    expect(scrollIntoView).toHaveBeenCalledTimes(1);
    expect(scrollIntoView).toHaveBeenCalledWith({ block: "nearest" });
    expect(scrollIntoView.mock.contexts[0]).toBe(container.querySelector(".error"));
  });

  it("scrolls again when another error replaces the first", () => {
    mocks.useConversion.mockReturnValue(baseConversion({ error: revealError }));
    const { rerender } = render(<App />);
    mocks.useConversion.mockReturnValue(baseConversion({ error: { ...revealError } }));
    rerender(<App />);
    expect(scrollIntoView).toHaveBeenCalledTimes(2);
  });

  it("does not scroll on a re-render with the same error or without one", () => {
    const conversion = baseConversion({ error: revealError });
    mocks.useConversion.mockReturnValue(conversion);
    const { rerender } = render(<App />);
    rerender(<App />);
    expect(scrollIntoView).toHaveBeenCalledTimes(1);
    mocks.useConversion.mockReturnValue(baseConversion());
    rerender(<App />);
    expect(scrollIntoView).toHaveBeenCalledTimes(1);
  });

  it("scrolls to the box of a file that did not open, below the run's own error", () => {
    const conversion = baseConversion({ phase: listed("sheets"), error: revealError });
    mocks.useConversion.mockReturnValue(conversion);
    const { container, rerender } = render(<App />);
    scrollIntoView.mockClear();
    mocks.useConversion.mockReturnValue({ ...conversion, notOpened: { path: "/d/locked.xlsx", error: revealError, keep: false } });
    rerender(<App />);
    const boxes = container.querySelectorAll(".app > .error");
    expect(boxes).toHaveLength(2);
    expect(scrollIntoView).toHaveBeenCalledTimes(1);
    expect(scrollIntoView.mock.contexts[0]).toBe(boxes[1]);
  });

  it("scrolls to a new error above the box of a file that did not open", () => {
    const conversion = baseConversion({ phase: listed("sheets"), notOpened: { path: "/d/locked.xlsx", error: revealError, keep: false } });
    mocks.useConversion.mockReturnValue(conversion);
    const { container, rerender } = render(<App />);
    scrollIntoView.mockClear();
    mocks.useConversion.mockReturnValue({ ...conversion, error: { ...revealError } });
    rerender(<App />);
    const boxes = container.querySelectorAll(".app > .error");
    expect(boxes).toHaveLength(2);
    expect(scrollIntoView).toHaveBeenCalledTimes(1);
    expect(scrollIntoView.mock.contexts[0]).toBe(boxes[0]);
  });

  it.each(["sheets", "frames"] as const)("scrolls the %s list's notice into view", (name) => {
    mocks.useConversion.mockReturnValue(baseConversion({ phase: listed(name), error: revealError }));
    const { container } = render(<App />);
    expect(scrollIntoView.mock.contexts[0]).toBe(container.querySelector(".app > .error"));
  });

  const place = (top: number, bottom: number) => ({ top, bottom }) as DOMRect;
  const unsupported = { kind: "unsupported-input" as const, message: "", fields: { name: "notes.xyz" } };
  const openThenFail = (startTop: number, failed: Partial<ConversionResult> = { error: unsupported }) => {
    const { container, rerender } = render(<App />);
    const start = container.querySelector<HTMLElement>('[data-focus="start"]')!;
    container.querySelector<HTMLElement>(".app")!.getBoundingClientRect = () => place(40, 288);
    start.getBoundingClientRect = () => place(startTop, startTop + 36);
    start.focus();
    mocks.useConversion.mockReturnValue(baseConversion(failed));
    rerender(<App />);
    return start;
  };

  it.each([
    ["below", 288, { error: unsupported }],
    ["above", 4, { error: unsupported }],
    ["below", 288, { notOpened: { path: "/d/notes.xyz", error: unsupported, keep: false } }],
  ])("moves focus into the box when the focused button ends up %s the visible area", (_side, top, failed) => {
    openThenFail(top, failed);
    expect(document.activeElement?.textContent).toBe(t("chooseAnother"));
  });

  it.each([287, 5])("leaves focus on a button that is still partly in view at %i", (top) => {
    const start = openThenFail(top);
    expect(document.activeElement).toBe(start);
  });

  it("looks again once a font that the box was the first to use has loaded and made the box taller", async () => {
    let loaded = () => {};
    Object.defineProperty(document, "fonts", { configurable: true, value: { ready: new Promise<void>((resolve) => (loaded = resolve)) } });
    try {
      const start = openThenFail(250);
      expect(document.activeElement).toBe(start);
      start.getBoundingClientRect = () => place(290, 326);
      await act(async () => loaded());
      expect(document.activeElement?.textContent).toBe(t("chooseAnother"));
    } finally {
      Reflect.deleteProperty(document, "fonts");
    }
  });

  it("leaves focus outside the scrolling area alone", () => {
    const { container, rerender } = render(<App />);
    const outside = [...container.querySelectorAll<HTMLElement>("button")].find((button) => !button.closest(".app"))!;
    outside.focus();
    mocks.useConversion.mockReturnValue(baseConversion({ error: revealError }));
    rerender(<App />);
    expect(document.activeElement).toBe(outside);
  });

  it("shows the localized title and body when the hook reports an error", () => {
    const error = { kind: "read-failed" as const, message: "boom", fields: {} };
    mocks.useConversion.mockReturnValue(baseConversion({ error }));

    render(<App />);
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toContain(errorTitle(t, error.kind));
    expect(alert.textContent).toContain(errorBody(t, error));
  });

  it("offers Choose another file for an input error and reopens the picker", async () => {
    const error = { kind: "unsupported-input" as const, message: "boom", fields: {} };
    const conversion = baseConversion({ error });
    mocks.useConversion.mockReturnValue(conversion);
    mocks.openFileDialog.mockResolvedValue(["b.csv"]);

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: t("chooseAnother") }));
    await waitFor(() => expect(conversion.openPath).toHaveBeenCalledWith("b.csv"));
  });

  it("names a known unsupported format in place of the start screen and the banner", async () => {
    const error = { kind: "unsupported-input" as const, message: "boom", fields: { name: "IMG_0412.heic" } };
    const conversion = baseConversion({ error });
    mocks.useConversion.mockReturnValue(conversion);
    mocks.openFileDialog.mockResolvedValue(["b.csv"]);

    render(<App />);
    expect(screen.getByRole("heading", { name: t("refusalTitle", { format: "HEIC" }) })).toBeTruthy();
    expect(screen.getByText(t("refusalPatent", { format: "HEIC" }))).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByText(t("startTitle"))).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: t("chooseAnother") }));
    await waitFor(() => expect(conversion.openPath).toHaveBeenCalledWith("b.csv"));
  });

  it.each([["IMG_0412.heic", "HEIC", true], ["IMG_0412.avif", "AVIF", false]])("says for %s whether an add-on can convert it", (name, format, addon) => {
    const kind = addon ? ("missing-addon" as const) : ("unsupported-input" as const);
    mocks.useConversion.mockReturnValue(baseConversion({ error: { kind, message: "boom", fields: { name, path: `/d/${name}`, format } } }));

    render(<App />);
    expect(screen.getByRole("heading", { name: t("refusalTitle", { format }) })).toBeTruthy();
    expect(screen.queryByText(t("refusalAddon", { format })) !== null).toBe(addon);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it.each(["IMG_0412.heic", "notes.xyz"])("says in the status line that %s can't be converted, not that all is ready", (name) => {
    mocks.useConversion.mockReturnValue(baseConversion({ error: { kind: "unsupported-input", message: "boom", fields: { name } } }));
    render(<App />);
    expect(document.querySelector(".status [data-status]")!.textContent).toBe(`Can’t convert ${name}`);
  });

  it("names a locked file in the status line after it was refused", () => {
    const fields = { path: "C:\\data\\budget.xlsx", code: "encrypted", detail: "", stage: "open" };
    mocks.useConversion.mockReturnValue(baseConversion({ error: { kind: "document-refused", message: "boom", fields } }));
    render(<App />);
    expect(document.querySelector(".status [data-status]")!.textContent).toBe("Can’t convert budget.xlsx");
  });

  it("gives a known type's own reason when it is refused beside an open file", () => {
    const error = { kind: "unsupported-input" as const, message: "boom", fields: { name: "IMG_0412.heic", path: "/d/IMG_0412.heic" } };
    const phase = { name: "ready" as const, path: "/d/orders.csv", info: INFO, sheet: null };
    mocks.useConversion.mockReturnValue(baseConversion({ phase, notOpened: { path: "/d/IMG_0412.heic", error, keep: false } }));
    render(<App />);
    const said = screen.getByRole("alert").textContent;
    expect(said).toContain("Iqleb doesn’t convert HEIC");
    expect(said).toContain(t("refusalPatent", { format: "HEIC" }));
    expect(document.querySelector(".status [data-status]")!.textContent).toBe("Ready");
  });

  it("keeps the banner for an unsupported file whose format has no name", () => {
    const error = { kind: "unsupported-input" as const, message: "boom", fields: { name: "notes.xyz" } };
    mocks.useConversion.mockReturnValue(baseConversion({ error }));

    render(<App />);
    expect(screen.getByRole("alert")).toBeTruthy();
    expect(screen.getByText(t("startTitle"))).toBeTruthy();
    expect(document.querySelector(".refusal")).toBeNull();
  });

  it("closes the Inspect panel that lies over the box of a file that did not open", () => {
    const style = document.head.appendChild(document.createElement("style"));
    style.textContent = ".frame__body > .endpanel { position: absolute; }";
    const conversion = baseConversion({ phase: { name: "ready", path: "/d/orders.csv", info: INFO, sheet: null } });
    mocks.useConversion.mockReturnValue(conversion);
    const { rerender } = render(<App />);
    fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
    expect(screen.getByRole("complementary")).toBeTruthy();
    const error = { kind: "read-failed" as const, message: "in use", fields: { path: "locked.xlsx" } };
    mocks.useConversion.mockReturnValue({ ...conversion, notOpened: { path: "/d/locked.xlsx", error, keep: false } });
    rerender(<App />);
    expect(screen.queryByRole("complementary")).toBeNull();
    style.remove();
  });

  it("names the file that did not open and tries that file again, not the open one", () => {
    const error = { kind: "read-failed" as const, message: "in use", fields: { path: "locked.xlsx" } };
    const conversion = baseConversion({ phase: { name: "inspecting", path: "/d/orders.csv" }, notOpened: { path: "/d/locked.xlsx", error, keep: true } });
    mocks.useConversion.mockReturnValue(conversion);

    render(<App />);
    expect(screen.getByRole("alert").textContent).toContain("locked.xlsx: ");
    expect(scrollIntoView).toHaveBeenCalledWith({ block: "nearest" });
    fireEvent.click(screen.getByRole("button", { name: t("tryAgain") }));
    expect(conversion.openPath).toHaveBeenCalledWith("/d/locked.xlsx", undefined, true);
    fireEvent.click(screen.getByRole("button", { name: t("dismiss") }));
    expect(conversion.dismissNotOpened).toHaveBeenCalledOnce();
    expect(conversion.dismissError).not.toHaveBeenCalled();
  });

  it("offers no Try again on the banner without a file", () => {
    mocks.useConversion.mockReturnValue(baseConversion({ error: { kind: "io", message: "boom", fields: {} } }));

    render(<App />);
    expect(screen.queryByRole("button", { name: t("tryAgain") })).toBeNull();
  });

  it("shows no banner when there is no error", () => {
    render(<App />);
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("App settings panel", () => {
  it("reports a language change through setLang", () => {
    const settings = baseSettings();
    mocks.useSettings.mockReturnValue(settings);

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    fireEvent.click(screen.getByRole("button", { name: new RegExp(`^${t("settingsAppearance")}`) }));
    fireEvent.change(screen.getByRole("combobox", { name: t("language") }), { target: { value: "ar" } });

    expect(settings.setLang).toHaveBeenCalledWith("ar");
  });

  it("reports a theme chosen on the Appearance page through setTheme", () => {
    const settings = baseSettings();
    mocks.useSettings.mockReturnValue(settings);

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    fireEvent.click(screen.getByRole("button", { name: new RegExp(`^${t("settingsAppearance")}`) }));
    fireEvent.change(screen.getByRole("combobox", { name: t("theme") }), { target: { value: "dark" } });

    expect(settings.setTheme).toHaveBeenCalledWith("dark");
  });
});

describe("App file dialog extension filter", () => {
  const dialogExtensions = async (userAgent: string) => {
    vi.stubGlobal("navigator", { userAgent });
    mocks.openFileDialog.mockResolvedValue(null);
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: t("startOpenFiles") }));
    await waitFor(() => expect(mocks.openFileDialog).toHaveBeenCalledOnce());
    const options = mocks.openFileDialog.mock.calls[0][0];
    return options.filters[0].extensions as string[];
  };

  it("lists every extension in lower and upper case on Linux", async () => {
    const extensions = await dialogExtensions("Mozilla/5.0 (X11; Linux x86_64)");
    const base = [...INPUT_EXTENSIONS, "dat", ...COMPRESSION_EXTENSIONS];
    for (const extension of base) {
      expect(extensions).toContain(extension);
      expect(extensions).toContain(extension.toUpperCase());
    }
    expect(new Set(extensions).size).toBe(extensions.length);
  });

  it.each([
    ["macOS", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)"],
    ["Windows", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)"],
  ])("lists each extension once on %s", async (_name, userAgent) => {
    const extensions = await dialogExtensions(userAgent);
    expect(extensions).toEqual([...INPUT_EXTENSIONS, "dat", ...COMPRESSION_EXTENSIONS]);
  });
});

describe("App mark", () => {
  it("leaves the open file through the path New conversion takes, also in a 560 px window", () => {
    const ready = { name: "ready" as const, path: "big/report.csv", info: INFO, sheet: null };
    for (const narrow of [false, true]) {
      vi.stubGlobal("matchMedia", (query: string) => ({
        matches: narrow && query === "(max-width: 560px)",
        addEventListener: () => {},
        removeEventListener: () => {},
      }));
      const conversion = baseConversion({ phase: ready });
      mocks.useConversion.mockReturnValue(conversion);
      render(<App />);
      fireEvent.click(screen.getByRole("button", { name: t("startScreenName") }));
      expect(conversion.startNew).toHaveBeenCalledOnce();
      expect(conversion.reset).not.toHaveBeenCalled();
      cleanup();
    }
  });
});

it("names a whole drive that is being converted, which has no file name", async () => {
  mocks.useConversion.mockReturnValue(baseConversion({ phase: folderReady(), waitFor: "D:\\" }));
  render(<App />);
  await act(async () => {});
  expect(screen.getByRole("button", { name: "Convert 5 files" }).getAttribute("aria-description")).toBe("Wait for D:\\ to finish");
});

describe("App past run", () => {
  it.each([false, true])("converts the run on screen again, but not while another conversion runs (%s)", async (waiting) => {
    const entry = historyEntry({ id: "one", status: "stopped", outputs: [], outputCount: 0, inputs: ["big/orders.csv"], inputCount: 1 });
    mocks.history = [entry];
    const conversion = baseConversion({ phase: { name: "past", entry }, waitFor: waiting ? "big/other.csv" : null });
    mocks.useConversion.mockReturnValue(conversion);
    render(<App />);
    await act(async () => {});
    fireEvent.click(screen.getByRole("button", { name: t("convertAgain") }));
    expect(conversion.convertPastAgain).toHaveBeenCalledTimes(waiting ? 0 : 1);
  });

  it("starts over when the run on screen is no longer in the list", async () => {
    const reset = vi.fn();
    const entry = historyEntry({ id: "gone" });
    mocks.useConversion.mockReturnValue(baseConversion({ phase: { name: "past", entry }, reset }));
    render(<App />);
    await waitFor(() => expect(reset).toHaveBeenCalled());
  });

  it("keeps the past run on screen when history failed to load or is still loading", () => {
    const reset = vi.fn();
    const entry = historyEntry({ id: "kept" });
    mocks.historyLoaded = false;
    mocks.useConversion.mockReturnValue(baseConversion({ phase: { name: "past", entry }, reset }));
    const { rerender } = render(<App />);
    expect(reset).not.toHaveBeenCalled();

    mocks.historyLoaded = true;
    mocks.historyLoadFailed = true;
    rerender(<App />);
    expect(reset).not.toHaveBeenCalled();
  });

  it("does not treat inspecting the same path in a new conversion as a re-read of the previous conversion", () => {
    const ready = { name: "ready" as const, path: "big/report.csv", info: INFO, sheet: null };
    mocks.useConversion.mockReturnValue(baseConversion({ selectedId: "c1", phase: ready }));
    const { rerender } = render(<App />);
    expect(screen.getByRole("button", { name: t("convert") })).toBeTruthy();

    mocks.useConversion.mockReturnValue(
      baseConversion({ selectedId: "c2", phase: { name: "inspecting", path: "big/report.csv" } }),
    );
    rerender(<App />);
    expect(screen.getByText(t("reading", { name: "report.csv" }))).toBeTruthy();
    expect(screen.queryByRole("button", { name: t("convert") })).toBeNull();
  });
});

describe("App run list on a narrow window", () => {
  const twoRuns = [historyEntry({ id: "one" }), historyEntry({ id: "two", name: "second.csv" })];
  const width = (narrow: boolean) =>
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: narrow && query === "(max-width: 560px)",
      addEventListener: () => {},
      removeEventListener: () => {},
    }));
  const list = () => screen.queryByRole("navigation", { name: t("conversions") });

  it("opens by itself on idle or past once there is a history entry on a wide window", () => {
    mocks.history = twoRuns.slice(0, 1);
    width(false);
    render(<App />);
    expect(list()).toBeTruthy();
    cleanup();
    mocks.useConversion.mockReturnValue(baseConversion({ phase: { name: "past", entry: twoRuns[0] } }));
    render(<App />);
    expect(list()).toBeTruthy();
  });

  it("stays closed with one active open file and no history", () => {
    const ready = { name: "ready" as const, path: "big/report.csv", info: INFO, sheet: null };
    mocks.history = [];
    mocks.useConversion.mockReturnValue(
      baseConversion({
        phase: ready,
        selectedId: "c1",
        conversions: [{ ...newConversion("c1", 1), phase: ready }],
      }),
    );
    width(false);
    render(<App />);
    expect(list()).toBeNull();
  });

  it("stays closed when there are no conversions", () => {
    mocks.history = [];
    width(false);
    render(<App />);
    expect(list()).toBeNull();
  });

  it("stays closed at 560 px until the person opens it, and then closes on their action too", () => {
    mocks.history = twoRuns;
    width(true);
    render(<App />);
    expect(list()).toBeNull();
    const toggle = screen.getByRole("button", { name: t("conversions") });
    fireEvent.click(toggle);
    expect(list()).toBeTruthy();
    fireEvent.click(toggle);
    expect(list()).toBeNull();
  });
});

describe("App run list after New conversion", () => {
  const ready = { name: "ready" as const, path: "/d/report.csv", info: INFO, sheet: null };
  const report = { ...newConversion("report", 1), phase: ready };
  const show = (selectedId: string, phase: ConversionResult["phase"]) =>
    mocks.useConversion.mockReturnValue(
      baseConversion({ phase, selectedId, conversions: [{ ...report, phase: selectedId === "report" ? phase : ready }] }),
    );

  afterEach(() => vi.restoreAllMocks());

  it("shows the row again when it is selected again, but not when its file is only read again", () => {
    mocks.history = [historyEntry({ id: "one" }), historyEntry({ id: "two" })];
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      if (this.matches("nav.runlist")) return new DOMRect(0, 100, 240, 200);
      return this.dataset.run === "report" ? new DOMRect(0, 100 - this.closest("nav")!.scrollTop, 240, 32) : new DOMRect();
    });
    show("report", ready);
    const { rerender } = render(<App />);
    const list = screen.getByRole("navigation", { name: t("conversions") });
    list.scrollTop = 500;
    show("report", { name: "inspecting", path: ready.path });
    rerender(<App />);
    expect(document.querySelector('[data-run="report"]')).toBeNull();
    show("report", ready);
    rerender(<App />);
    expect(list.scrollTop).toBe(500);
    show("new", { name: "idle" });
    rerender(<App />);
    show("report", ready);
    rerender(<App />);
    expect(list.scrollTop).toBe(0);
  });
});

describe("App removing the shown conversion", () => {
  const ready = (path: string) => ({ name: "ready" as const, path, info: INFO, sheet: null });
  const removeShown = () => {
    fireEvent.click(screen.getByRole("button", { name: t("more") }));
    fireEvent.click(screen.getByRole("menuitem", { name: t("removeFromList") }));
  };
  const announced = () => document.querySelector('p[aria-live="polite"]:not([data-opened-file], [data-drag-heading])')!.textContent;

  beforeEach(() => mocks.forget.mockReset());

  it("drops every stored run of the conversion, says so, and focuses the start screen left behind", async () => {
    let current = baseConversion({ phase: ready("big/orders.csv") });
    const remove = vi.fn(() => {
      current = baseConversion();
      return { ids: ["gui-1", "gui-2"], name: "orders.csv" };
    });
    current = { ...current, remove };
    mocks.useConversion.mockImplementation(() => current);

    render(<App />);
    removeShown();

    expect(remove).toHaveBeenCalledTimes(1);
    expect(mocks.forget.mock.calls).toEqual([[["gui-1", "gui-2"]]]);
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(announced()).toBe("Removed orders.csv"));
    expect(screen.getByText(t("startTitle"))).toBeTruthy();
    expect(document.activeElement).toBe(document.querySelector('[data-focus="start"]'));
  });

  it("focuses More on the conversion shown next", async () => {
    let current = baseConversion({ phase: ready("big/orders.csv") });
    current = {
      ...current,
      remove: vi.fn(() => {
        current = baseConversion({ phase: ready("big/older.csv") });
        return { ids: [], name: "orders.csv" };
      }),
    };
    mocks.useConversion.mockImplementation(() => current);

    render(<App />);
    removeShown();

    await waitFor(() => expect(announced()).toBe("Removed orders.csv"));
    expect(mocks.forget).not.toHaveBeenCalled();
    expect(screen.getByRole("heading", { level: 2 }).textContent).toContain("older.csv");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("more") }));
  });

  it("focuses More on an earlier run shown next, where the panel is a new one", async () => {
    const entry = historyEntry({ id: "old", name: "older.csv", inputs: ["big/older.csv"] });
    mocks.history = [entry];
    let current = baseConversion({ phase: ready("big/orders.csv") });
    current = {
      ...current,
      remove: vi.fn(() => {
        current = baseConversion({ phase: { name: "past", entry } });
        return { ids: [], name: "orders.csv" };
      }),
    };
    mocks.useConversion.mockImplementation(() => current);

    render(<App />);
    removeShown();

    await waitFor(() => expect(announced()).toBe("Removed orders.csv"));
    expect(document.querySelector("[data-past]")).toBeTruthy();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("more") }));
  });

  it("focuses More, not Cancel, on a running conversion shown next", async () => {
    const entry = historyEntry({ id: "old", name: "older.csv", inputs: ["big/older.csv"] });
    mocks.history = [entry];
    let current = baseConversion({ phase: { name: "past", entry } });
    current = {
      ...current,
      remove: vi.fn(() => {
        current = baseConversion({
          phase: {
            name: "converting",
            path: "big/orders.csv",
            info: INFO,
            to: "parquet",
            rows: 10,
            percent: 50,
            operationId: "op-1",
            stage: null,
            completedPages: null,
            totalPages: null,
            cancelRequested: false,
          },
        });
        return { ids: ["old"], name: "older.csv" };
      }),
    };
    mocks.useConversion.mockImplementation(() => current);

    render(<App />);
    removeShown();

    await waitFor(() => expect(document.querySelector('[data-focus="progress"]')).toBeTruthy());
    expect(mocks.forget.mock.calls).toEqual([[["old"]]]);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("more") }));
  });

  it("says nothing and forgets nothing when the conversion cannot be removed", () => {
    mocks.useConversion.mockReturnValue(baseConversion({ phase: ready("big/orders.csv") }));
    render(<App />);
    removeShown();
    expect(mocks.forget).not.toHaveBeenCalled();
    expect(announced()).toBe("");
  });

  it("announces the removal in the language in use", async () => {
    mocks.useSettings.mockReturnValue(baseSettings({ lang: "ar" }));
    const ar = makeTranslator("ar");
    let current = baseConversion({ phase: ready("big/orders.csv") });
    current = {
      ...current,
      remove: vi.fn(() => {
        current = baseConversion();
        return { ids: ["gui-1"], name: "orders.csv" };
      }),
    };
    mocks.useConversion.mockImplementation(() => current);

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: ar("more") }));
    fireEvent.click(screen.getByRole("menuitem", { name: ar("removeFromList") }));

    await waitFor(() => expect(announced()).toBe(ar("removedFromList", { name: "orders.csv" })));
    expect(announced()).toBe("أُزيل \u2068orders.csv\u2069");
  });

  it("has no More button and no Open with while a file is being read", () => {
    mocks.useConversion.mockReturnValue(baseConversion({ phase: { name: "inspecting", path: "big/orders.csv" } }));
    render(<App />);
    expect(screen.queryByRole("button", { name: t("more") })).toBeNull();
    expect(screen.queryByRole("button", { name: t("openWith") })).toBeNull();
  });
});

describe("App says a failed read through one live region", () => {
  const error = { kind: "read-failed" as const, message: "Failed while reading '/d/locked.csv': in use", fields: { path: "/d/locked.csv", detail: "in use" } };
  const heic = { kind: "unsupported-input" as const, message: "m", fields: { name: "locked.heic", path: "/d/locked.heic" } };
  const ready = { name: "ready" as const, path: "/d/orders.csv", info: INFO, sheet: null };

  it.each<[string, Partial<ConversionResult>, string]>([
    ["with nothing else open", { error }, "/d/locked.csv"],
    ["beside the file that stays open", { phase: ready, notOpened: { path: "/d/locked.csv", error, keep: false } }, "locked.csv: "],
    ["on the stage whose text options could read it", { phase: { name: "unread", path: "/d/locked.csv", sheet: null }, error }, "/d/locked.csv"],
    ["in place of the start screen for a format Iqleb does not read", { error: heic }, "HEIC"],
  ])("%s", (_, after, named) => {
    mocks.useConversion.mockReturnValue(baseConversion({ phase: { name: "inspecting", path: "/d/locked.csv" } }));
    const { rerender } = render(<App />);
    mocks.useConversion.mockReturnValue(baseConversion(after));
    const said = heard(() => rerender(<App />));
    expect(said).toHaveLength(1);
    expect(said[0]).toContain(named);
  });
});

describe("a file the text options could not read", () => {
  const refused = { kind: "duplicate-column" as const, message: "m", fields: { path: "/x/a.csv", name: "id" } };
  const unread = (over: Partial<ConversionResult> = {}) => {
    mocks.useConversion.mockReturnValue(
      baseConversion({ phase: { name: "unread", path: "/x/a.csv", sheet: null }, error: refused, ...over }),
    );
    return render(<App />);
  };

  it("opens on the file stage with the failure on the action bar and no error box or convert row", () => {
    unread();
    const stage = document.querySelector(".panel.filestage")!;
    expect(stage.querySelector(".filehead .filename")!.textContent).toBe("a.csv");
    const bar = stage.querySelector('.bar[data-face="failed"]')!;
    expect(bar.textContent).toContain(errorTitle(t, refused.kind, refused.fields));
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    expect(document.querySelector(".error, .convert-row, details.advanced, .primary")).toBeNull();
  });

  it("opens Inspect on the Input group and re-reads from it", () => {
    const applyDialect = vi.fn();
    unread({ applyDialect });
    const group = document.querySelector<HTMLElement>('aside.endpanel [data-group="input"]')!;
    fireEvent.click(within(group).getByLabelText(t("noHeader")));
    expect(applyDialect).toHaveBeenCalledWith({ ...NO_DIALECT, noHeader: true });
  });
});
