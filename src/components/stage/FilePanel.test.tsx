import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { FilePanel } from "./FilePanel";
import { inspection } from "../../testing/inspection";
import { TARGETS } from "../../formats";
import { NO_DIALECT, type Dialect } from "../../state";
import type { AppError, DesktopInspection } from "../../ipc.generated";
import { filePanel } from "../../testing/stagePanels";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

const original = { ...TARGETS };

afterEach(() => {
  cleanup();
  Object.assign(TARGETS, original);
});

const noop = () => {};
const settingSaid = (id: string) =>
  document.getElementById(document.querySelector(`.adjust [data-setting="${id}"] select`)!.getAttribute("aria-describedby")!)!.textContent;

describe("FilePanel document inspection", () => {
  it("shows the text preview without conversion controls or notices", () => {
    TARGETS.docx = [];
    const info: DesktopInspection = inspection({
      format: "docx",
      family: "document",
      document: {
        sections: 2,
        paragraphs: 6,
        runs: 9,
        headings: 1,
        tables: 1,
        images: 1,
        hyperlinks: 2,
        headerParagraphs: 1,
        footerParagraphs: 1,
        characters: 42,
        textPreview: "A bounded DOCX preview.",
        diagnostics: [
          {
            code: "unsupported-content",
            severity: "warning",
            location: {
              packagePart: "word/document.xml",
              page: null,
              slide: null,
              object: null,
            },
            construct: "tracked change",
            action: "omitted",
            fidelityImpact: "partial-content",
            message: "Tracked changes were omitted.",
          },
        ],
      },
    });

    render(
      filePanel({ name: "ready", path: "report.docx", info, sheet: null }),
    );

    expect(screen.getByRole("region", { name: "Text preview" })).toBeTruthy();
    expect(screen.getByText("A bounded DOCX preview.")).toBeTruthy();
    expect(screen.queryByText("42")).toBeNull();
    expect(document.querySelector(".notices, [data-count]")).toBeNull();
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.queryByRole("combobox")).toBeNull();
    expect(screen.queryByRole("button", { name: "Convert" })).toBeNull();
  });
});

describe("FilePanel PDF-to-DOCX workflow", () => {
  const info: DesktopInspection = inspection({
    format: "pdf",
    family: "document",
    pdf: {
      pages: 3,
      positionedText: 5,
      tables: 1,
      images: 2,
      imageFallbackPages: 1,
      textPreview: "Editable text from the PDF.",
      diagnostics: [],
    },
  });

  function renderPdf(
    phase: Extract<
      Parameters<typeof FilePanel>[0]["phase"],
      { name: "ready" | "converting" }
    >,
    onCancel = vi.fn(),
  ) {
    TARGETS.pdf = ["docx"];
    render(
      filePanel(phase, {}, { target: "docx", onCancel, onAgain: undefined }),
    );
  }

  it("puts the Word consequences above Convert and describes Convert with them", () => {
    renderPdf({ name: "ready", path: "report.pdf", info, sheet: null });

    expect(Array.from(document.querySelectorAll(".meta li"), (li) => li.textContent)).toEqual([
      "PDF",
      "3 pages",
      "1 table",
      "2 pictures",
      "1 scanned page",
    ]);
    expect(screen.getByText("Editable text from the PDF.")).toBeTruthy();
    const token = document.getElementById("notice-token")!;
    expect(token.closest(".bar")).toBeTruthy();
    fireEvent.click(token);
    expect(Array.from(screen.getByRole("dialog").querySelectorAll("b"), (title) => title.textContent)).toEqual([
      "Warning: 1 page stays a picture",
      "Word output is editable, not identical",
    ]);
    expect(document.querySelector(".notice")).toBeNull();
    expect(screen.getByRole("button", { name: "Convert" }).getAttribute("aria-describedby")).toBe("notice-token");
    expect(screen.getByRole("button", { name: "Convert to: DOCX. Choose target" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Convert" })).toBeTruthy();
  });

  it("lists the targets by their short names", () => {
    TARGETS.csv = ["parquet", "xlsx"];
    renderPanel({ name: "ready", path: "semi.csv", info: tabularInfo, sheet: null }, "xlsx");
    fireEvent.click(screen.getByRole("button", { name: "Convert to: XLSX. Choose target" }));
    const names = within(screen.getByRole("listbox")).getAllByRole("option").map((option) => option.textContent);
    expect(names).toContain("XLSX");
    expect(names).not.toContain("Excel");
  });

  it("describes the page size of a table set by hand with A4, the size it prints on by default", () => {
    TARGETS.csv = ["pdf"];
    renderPanel({ name: "ready", path: "semi.csv", info: tabularInfo, sheet: null }, "pdf", false, null, {
      pdf: { pageSize: "letter", marginMm: 0, orientation: "auto", repeatHeader: true, sheets: "combined" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^Settings: US Letter \(set by you\)/ }));
    expect(settingSaid("pageSize")).toBe(
      "Set by you; the default is A4",
    );
  });

  it.each([
    ["pdf", "xlsx", "all of them"],
    ["pdf", "ods", "all of them"],
    ["mbox", "markdown", "all of them"],
    ["pdf", "csv", "the first one"],
    ["xlsx", "csv", "the first one"],
  ])("describes the sheet of %s to %s set by hand with its default", (format, target, expected) => {
    TARGETS[format] = [target];
    const info = inspection({ format: format as DesktopInspection["format"], family: format === "pdf" ? "document" : "tabular", sheetNames: ["one", "two"] });
    renderPanel({ name: "ready", path: `in.${format}`, info, sheet: "two" }, target);
    fireEvent.click(document.querySelector(".planline")!);
    expect(settingSaid("sheet")).toBe(
      `Set by you; the default is ${expected}`,
    );
  });

  it.each([
    ["every text", "text", false, "Every column as text"],
    ["detected", "guessed", true, "Detected"],
  ] as const)("describes column types set by hand with the default of the settings: %s", (_, columnTypesDefault, allStrings, expected) => {
    TARGETS.csv = ["parquet"];
    renderPanel({ name: "ready", path: "semi.csv", info: tabularInfo, sheet: null }, "parquet", false, null, {
      columnTypesDefault,
      dialect: { ...NO_DIALECT, allStrings },
    });
    fireEvent.click(document.querySelector(".planline")!);
    expect(settingSaid("columnTypes")).toBe(
      `Set by you; the default is ${expected}`,
    );
  });

  it.each([
    ["the sheet opened in place of a blank first one", "Data", false],
    ["another sheet of that workbook", "Other", true],
  ])("counts %s as set by hand only when it was chosen", (_, sheet, set) => {
    TARGETS.xlsx = ["csv"];
    const info = inspection({ format: "xlsx", sheetNames: ["Cover", "Data", "Other"], inspectedSheet: "Data", skippedEmptySheet: "Cover" });
    renderPanel({ name: "ready", path: "in.xlsx", info, sheet }, "csv");
    fireEvent.click(document.querySelector(".planline")!);
    expect(!!document.querySelector('.adjust [data-setting="sheet"]')).toBe(set);
  });

  it.each([
    ["workbook whose blank first sheet was skipped", "xlsx", "Other"],
    ["mailbox, whose default is every message", "mbox", "Data"],
  ])("resets the sheet of a %s to the one the app opens by itself", (_, format, sheet) => {
    TARGETS[format] = ["markdown"];
    const onSheetChange = vi.fn();
    const info = inspection({ format: format as DesktopInspection["format"], sheetNames: ["Cover", "Data", "Other"] });
    renderPanel({ name: "ready", path: `in.${format}`, info, sheet }, "markdown", false, null, { onSheetChange });
    fireEvent.click(document.querySelector(".planline")!);
    fireEvent.click(screen.getByRole("button", { name: "Reset" }));
    expect(onSheetChange).toHaveBeenCalledExactlyOnceWith(null);
  });

  it.each(["ods", "csv"])("says PDF to %s writes the chosen table even when it is the first one", (target) => {
    TARGETS.pdf = [target];
    const info = inspection({ format: "pdf", family: "document", sheetNames: ["p1-t1", "p1-t2"], pdf: { pages: 1, textPreview: "", diagnostics: [] } as unknown as DesktopInspection["pdf"] });
    renderPanel({ name: "ready", path: "in.pdf", info, sheet: "p1-t1" }, target);
    expect(document.querySelector(".planline")!.textContent).toContain("The chosen table, as text");
  });

  it("shows page progress and requests cooperative cancellation", () => {
    const onCancel = vi.fn();
    renderPdf(
      {
        name: "converting",
        path: "report.pdf",
        info,
        to: "docx",
        rows: 1,
        percent: 25,
        operationId: "gui-test-1",
        stage: "reflowing",
        completedPages: 1,
        totalPages: 3,
        cancelRequested: false,
      },
      onCancel,
    );

    expect(document.querySelector(".bar__plan")!.textContent).toBe("Reflowed 1 of 3 pages");
    expect(document.querySelector(".bar__figures")!.textContent).toBe("25%");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onCancel).toHaveBeenCalledOnce();
  });
});

const tabularInfo: DesktopInspection = inspection({
  columns: [
    {
      name: "id",
      type: "integer",
      stats: {
        nullCount: 0,
        min: "1",
        max: "10",
        distinct: 10,
        distinctExact: true,
      },
    },
  ],
  rowCount: 10,
  statsScope: { source: "scan", rows: 10, complete: true },
});

type ReadyOverrides = Parameters<typeof filePanel>[2];

function readyTabular(info: DesktopInspection, applyDialect: (d: Dialect) => void = noop, over: ReadyOverrides = {}) {
  TARGETS.csv = ["parquet"];
  return filePanel({ name: "ready", path: "semi.csv", info, sheet: null }, {}, { applyDialect, ...over });
}

function renderReadyTabular(info: DesktopInspection, applyDialect: (d: Dialect) => void = noop, over: ReadyOverrides = {}) {
  render(readyTabular(info, applyDialect, over));
}

describe("FilePanel meta line", () => {
  it("lists the format name and counts as separate items, and targets by name", () => {
    renderReadyTabular(tabularInfo);
    expect(Array.from(document.querySelectorAll(".meta li"), (li) => li.textContent)).toEqual([
      "CSV",
      "10 rows",
      "1 column",
    ]);
    fireEvent.click(screen.getByRole("button", { name: /^Convert to: / }));
    expect(within(screen.getByRole("listbox")).getAllByRole("option").map((option) => option.textContent)).toEqual(["Parquet"]);
  });

  it("leaves out a row count the reader doesn't know", () => {
    renderReadyTabular({ ...tabularInfo, rowCount: null });
    expect(Array.from(document.querySelectorAll(".meta li"), (li) => li.textContent)).toEqual(["CSV", "1 column"]);
  });

  it("adds the file size after the row count", () => {
    renderReadyTabular({ ...tabularInfo, fileBytes: 3 * 1024 * 1024 });
    expect(Array.from(document.querySelectorAll(".meta li"), (li) => li.textContent)).toEqual(["CSV", "10 rows", "3.0 MB", "1 column"]);
  });
});

describe("FilePanel estimate", () => {
  it("gives a time band beside Convert for a benchmarked pair", () => {
    renderReadyTabular({ ...tabularInfo, fileBytes: 7_000 * 1024 * 1024 });
    expect(document.querySelector(".bar__estimate")!.textContent).toBe("2–4 minutes");
  });

  it("gives no estimate without a file size", () => {
    renderReadyTabular(tabularInfo);
    expect(document.querySelector(".bar__estimate")).toBeNull();
  });
});

describe("FilePanel separator notice", () => {
  it("names the detected separator above the table and offers the extension's one", () => {
    const applyDialect = vi.fn();
    renderReadyTabular({ ...tabularInfo, suggestedDelimiter: ";" }, applyDialect);

    fireEvent.click(document.querySelector("[data-count]")!);
    expect(screen.getByRole("dialog").textContent).toContain("Read with semicolons as the separator");
    fireEvent.click(screen.getByRole("button", { name: "Read it with commas" }));
    expect(applyDialect).toHaveBeenCalledWith({ ...NO_DIALECT, delimiter: "," });
  });

  it("shows no data notice without a suggested delimiter", () => {
    renderReadyTabular(tabularInfo);

    expect(document.querySelector(".notices")).toBeNull();
  });

  it("warns that a file may not be a table", () => {
    renderReadyTabular({ ...tabularInfo, looksNonTabular: true });

    expect(screen.getByText("This may not be a table")).toBeTruthy();
  });
});

describe("FilePanel column findings", () => {
  it("marks a column read as text and keeps background facts under the table", () => {
    renderReadyTabular({
      ...tabularInfo,
      notes: ["wrapper note", "recovery note"],
      noteDetails: [
        { kind: "jsonWrapper", key: "orders", columns: [], count: null },
        { kind: "typeRecovery", key: null, columns: ["id"], count: 10000 },
      ],
    });

    expect(document.querySelector(".data thead .data__flag")).toBeTruthy();
    expect(document.querySelector("[data-count]")!.textContent).toContain("1 column was read as text");
    expect(document.querySelector(".facts")!.textContent).toBe("Rows come from the “orders” list, the largest in the file.");
    expect(screen.queryByText("recovery note")).toBeNull();
  });
});

describe("FilePanel errors", () => {
  it("shows a conversion error in the panel with a Dismiss button", () => {
    const onDismissError = vi.fn();
    renderReadyTabular(tabularInfo, noop, { error: { kind: "write-failed", message: "disk full", fields: {} }, onDismissError });

    expect(screen.getByRole("alert")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(onDismissError).toHaveBeenCalledOnce();
  });

  it("offers Try again for a transient failure and re-runs the conversion", () => {
    const onConvert = vi.fn();
    renderReadyTabular(tabularInfo, noop, { error: { kind: "write-failed", message: "disk full", fields: {} }, onConvert });

    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(onConvert).toHaveBeenCalledOnce();
  });

  it("offers no Try again for a failure that a retry cannot fix", () => {
    renderReadyTabular(tabularInfo, noop, { error: { kind: "empty-input", message: "empty", fields: {} } });

    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  });

  it("reports a cancelled conversion on the stopped face", () => {
    renderReadyTabular(tabularInfo, noop, { error: { kind: "cancelled", message: "", fields: {} } });

    expect(screen.queryByRole("alert")).toBeNull();
    expect(document.querySelector(".bar")!.getAttribute("data-face")).toBe("stopped");
    expect(document.querySelector(".bar__note")!.textContent).toBe("Stopped. No new file was saved; the original is unchanged.");
    expect(screen.getByRole("button", { name: "Convert" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Dismiss" })).toBeNull();
  });
});

describe("FilePanel tabular cancellation", () => {
  it("offers cancellation while a tabular conversion runs", () => {
    TARGETS.csv = ["parquet"];
    const onCancel = vi.fn();
    render(
      filePanel({
        name: "converting",
        path: "orders.csv",
        info: tabularInfo,
        to: "parquet",
        rows: 4,
        percent: 40,
        operationId: "gui-test-2",
        stage: null,
        completedPages: null,
        totalPages: null,
        cancelRequested: false,
      }, {}, { onCancel }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onCancel).toHaveBeenCalledOnce();
  });
});

describe("FilePanel Markdown document workflow", () => {
  it("shows the semantic preview and warnings with explicit document targets", () => {
    TARGETS.markdown = ["docx", "plain-text"];
    const info: DesktopInspection = inspection({
      format: "markdown",
      family: "document",
      document: {
        sections: 1,
        paragraphs: 2,
        runs: 4,
        headings: 1,
        tables: 1,
        images: 0,
        hyperlinks: 1,
        headerParagraphs: 0,
        footerParagraphs: 0,
        characters: 24,
        textPreview: "مرحبا — Markdown preview",
        diagnostics: [
          {
            code: "unsupported-content",
            severity: "warning",
            location: {
              packagePart: null,
              page: null,
              slide: null,
              object: "bytes 0..8",
            },
            construct: "block quote",
            action: "flattened",
            fidelityImpact: "minor",
            message: "Block quote styling was flattened.",
          },
        ],
      },
    });

    render(
      filePanel({ name: "ready", path: "notes.markdown", info, sheet: null }, {}, { target: "plain-text" }),
    );

    expect(Array.from(document.querySelectorAll(".meta li"), (li) => li.textContent)).toEqual(["Markdown", "1 table"]);
    expect(screen.getByText("مرحبا — Markdown preview")).toBeTruthy();
    expect(screen.getByText("Formatting becomes plain text")).toBeTruthy();
    expect(screen.queryByText(/formatting$/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /^Convert to: / }));
    expect(within(screen.getByRole("listbox")).getAllByRole("option").map((option) => option.getAttribute("data-value"))).toEqual(["docx", "plain-text"]);
    expect(screen.getByRole("button", { name: "Convert" })).toBeTruthy();
    expect(screen.queryByText(/pixel-identical/)).toBeNull();
  });
});

const imageInfo: DesktopInspection = inspection({
  format: "png",
  family: "image",
  image: { width: 60, height: 20, colorType: "RGBA8", frames: 1 },
});

const docxInfo: DesktopInspection = {
  ...imageInfo,
  format: "docx",
  family: "document",
  image: null,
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
    characters: 5,
    textPreview: "Notes",
    diagnostics: [],
  },
};

function converting(
  path: string,
  info: DesktopInspection,
): Extract<Parameters<typeof FilePanel>[0]["phase"], { name: "converting" }> {
  return {
    name: "converting",
    path,
    info,
    to: "parquet",
    rows: 0,
    percent: 0,
    operationId: "gui-test-3",
    stage: null,
    completedPages: null,
    totalPages: null,
    cancelRequested: false,
  };
}

function renderPanel(
  phase: Parameters<typeof FilePanel>[0]["phase"],
  target: string,
  allSheets = false,
  error: AppError | null = null,
  over: Partial<Parameters<typeof FilePanel>[0]> = {},
) {
  render(
    filePanel(phase, {}, { target, allSheets, error, onAgain: undefined, ...over }),
  );
}

describe("FilePanel error while converting", () => {
  it("shows a failed cancel beside the progress", () => {
    renderPanel(
      converting("orders.csv", tabularInfo),
      "parquet",
      false,
      { kind: "operation-in-progress", message: "Another conversion is already running.", fields: {} },
    );

    expect(screen.getByRole("alert").textContent).toContain("Iqleb ran into an unexpected problem");
    expect(screen.getByRole("button", { name: "Cancel" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  });
});

describe("FilePanel image inspection", () => {
  it("describes an image without row statistics or a schema table", () => {
    renderPanel({ name: "ready", path: "logo.png", info: imageInfo, sheet: null }, "jpg");

    expect(Array.from(document.querySelectorAll(".meta li"), (li) => li.textContent)).toEqual([
      "PNG",
      "60 × 20 px",
      "Has transparency",
    ]);
    expect(screen.queryByRole("table")).toBeNull();
  });
});

describe("FilePanel progress line", () => {
  it.each([
    ["logo.png", imageInfo, "jpg"],
    ["notes.docx", docxInfo, "markdown"],
    ["page.html", { ...docxInfo, format: "html" }, "docx"],
  ] as const)("reports the conversion of %s without counting rows", (path, info, target) => {
    renderPanel(converting(path, info), target);

    expect(document.querySelector(".bar__figures")!.textContent).toBe("0%");
    expect(document.querySelector(".bar__plan")).toBeNull();
  });

  it("counts rows while a tabular conversion runs", () => {
    renderPanel({ ...converting("orders.csv", tabularInfo), rows: 4, percent: 40 }, "parquet");

    expect(document.querySelector(".bar__plan")!.textContent).toBe("Reading row 4");
    expect(document.querySelector(".bar__figures")!.textContent).toBe("40%");
    expect(screen.getByText("Converting to Parquet")).toBeTruthy();
    expect(screen.getByText("The Parquet file appears when it’s complete. Cancel leaves nothing behind.")).toBeTruthy();
  });

  it("says nothing about rows until the engine reports one", () => {
    renderPanel({ ...converting("orders.csv", tabularInfo), rows: 0, percent: 10 }, "parquet");

    expect(document.querySelector(".bar__plan")).toBeNull();
    expect(document.querySelector(".bar__figures")!.textContent).toBe("10%");
  });
});

describe("FilePanel design contract", () => {
  it("exposes determinate progress to assistive technology", () => {
    renderPanel({ ...converting("orders.csv", tabularInfo), rows: 4, percent: 40 }, "parquet");

    const bar = screen.getByRole("progressbar", { name: "Converting orders.csv" });
    expect(bar.getAttribute("aria-valuemin")).toBe("0");
    expect(bar.getAttribute("aria-valuemax")).toBe("100");
    expect(bar.getAttribute("aria-valuenow")).toBe("40");
  });

  it("leaves the progress value unset while it is unknown", () => {
    renderPanel({ ...converting("orders.csv", tabularInfo), percent: null }, "parquet");

    expect(screen.getByRole("progressbar").hasAttribute("aria-valuenow")).toBe(false);
  });

  it("offers another file only while the file is ready", () => {
    renderPanel({ name: "ready", path: "orders.csv", info: tabularInfo, sheet: null }, "parquet");
    expect(screen.getByRole("button", { name: "Choose another file" })).toBeTruthy();
    cleanup();

    renderPanel(converting("orders.csv", tabularInfo), "parquet");
    expect(screen.queryByRole("button", { name: "Choose another file" })).toBeNull();
  });

  it("keeps Cancel in the action bar as its only button", () => {
    renderPanel(converting("orders.csv", tabularInfo), "parquet");

    const cancel = screen.getByRole("button", { name: "Cancel" });
    expect(cancel.closest('.bar[data-face="converting"]')).toBeTruthy();
    expect(document.querySelectorAll(".bar button")).toHaveLength(1);
  });

  it("tags the panel with the input family", () => {
    renderPanel({ name: "ready", path: "orders.csv", info: tabularInfo, sheet: null }, "parquet");
    expect(document.querySelector("section.panel")?.getAttribute("data-family")).toBe("tabular");
    cleanup();

    renderPanel({ name: "ready", path: "logo.png", info: imageInfo, sheet: null }, "jpg");
    expect(document.querySelector("section.panel")?.getAttribute("data-family")).toBe("image");
  });
});

describe("FilePanel multi-table terminology", () => {
  for (const [format, path, label, all, convert] of [
    ["sqlite", "shop.db", "Table", "All tables", "Convert 2 tables"],
    ["xlsx", "book.xlsx", "Sheet", "All sheets", "Convert 2 sheets"],
  ] as const) {
    it(`labels ${format} selection as ${label}`, () => {
      const info = { ...tabularInfo, format, sheetNames: ["a", "b"] };
      renderPanel({ name: "ready", path, info, sheet: "a" }, "parquet", true);
      expect(screen.getByText(label)).toBeTruthy();
      expect(screen.getByRole("option", { name: all })).toBeTruthy();
      expect(screen.getByRole("button", { name: convert })).toBeTruthy();
    });
  }
});

describe("FilePanel adjust stability and conversion scoping", () => {
  it("resets table focus when conversionId changes for the same path without remounting the panel", () => {
    TARGETS.csv = ["parquet"];
    const twoCols = inspection({
      columns: [
        { name: "a", type: "string", stats: { nullCount: 0, min: null, max: null, distinct: 1, distinctExact: true } },
        { name: "b", type: "string", stats: { nullCount: 0, min: null, max: null, distinct: 1, distinctExact: true } },
      ],
      sample: [["1", "2"]],
    });
    const phase = { name: "ready" as const, path: "orders.csv", info: twoCols, sheet: null };
    const view = render(filePanel(phase, {}, { conversionId: "c-1", target: "parquet" }));
    const panel = document.querySelector("section.panel");
    const firstCol = document.querySelector<HTMLElement>(".data__col")!;
    firstCol.focus();
    fireEvent.keyDown(firstCol, { key: "End" });
    expect([...document.querySelectorAll<HTMLElement>(".data__col")].map((col) => col.tabIndex)).toEqual([-1, 0]);

    view.rerender(filePanel(phase, {}, { conversionId: "c-2", target: "parquet" }));
    expect(document.querySelector("section.panel")).toBe(panel);
    expect([...document.querySelectorAll<HTMLElement>(".data__col")].map((col) => col.tabIndex)).toEqual([0, -1]);
  });

  it("closes the adjust popover when conversionId changes for the same path without remounting the panel", () => {
    TARGETS.csv = ["parquet"];
    const phase = { name: "ready" as const, path: "orders.csv", info: tabularInfo, sheet: null };
    const view = render(filePanel(phase, {}, { conversionId: "c-1", target: "parquet" }));
    const panel = document.querySelector("section.panel");
    fireEvent.click(document.querySelector(".planline")!);
    expect(document.querySelector(".adjust")).toBeTruthy();

    view.rerender(filePanel(phase, {}, { conversionId: "c-2", target: "parquet" }));
    expect(document.querySelector("section.panel")).toBe(panel);
    expect(document.querySelector(".adjust")).toBeNull();
  });
});
