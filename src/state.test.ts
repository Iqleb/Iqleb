import { describe, expect, it } from "vitest";
import { makeTranslator } from "./i18n";
import {
  slideLabels,
  NO_DIALECT,
  baseName,
  dialectArgs,
  clockText,
  durationText,
  formatBytes,
  fanoutRows,
  isBusy,
  phaseScreen,
  outcomeToRow,
  sizeChange,
  type Phase,
} from "./state";
import type { AppError, BatchFileOutcome } from "./ipc.generated";

const error: AppError = { kind: "read-failed", message: "boom", fields: {} };

function outcome(
  index: number,
  input: string,
  ok: boolean,
  rest: Partial<BatchFileOutcome> = {},
): BatchFileOutcome {
  return { index, input, ok, ...rest };
}

describe("fanoutRows — all-sheets fan-out rows", () => {
  it("finished: results are authoritative", () => {
    const rows = fanoutRows({
      name: "sheets",
      path: "book.xlsx",
      info: null as never,
      to: "csv",
      sheets: ["S1"],
      finished: true,
      saveTo: null,
      operationId: "op-1",
      cancelRequested: false,
      results: [outcome(0, "S1", true, { outputPath: "S1.csv" })],
    });
    expect(rows).toEqual([
      {
        input: "S1",
        status: "done",
        outputPath: "S1.csv",
        error: null,
        document: null,
      },
    ]);
  });

  it("in progress: sheets stay converting until their outcome lands", () => {
    const rows = fanoutRows({
      name: "sheets",
      path: "book.xlsx",
      info: null as never,
      to: "csv",
      sheets: ["S1", "S2"],
      finished: false,
      saveTo: null,
      operationId: "op-1",
      cancelRequested: false,
      results: [outcome(1, "S2", false, { error })],
    });
    expect(rows).toEqual([
      {
        input: "S1",
        status: "converting",
        outputPath: null,
        error: null,
        document: null,
      },
      { input: "S2", status: "failed", outputPath: null, error, document: null },
    ]);
  });
});

describe("fanoutRows — all-frames fan-out rows", () => {
  it("finished: results are authoritative", () => {
    const rows = fanoutRows({
      name: "frames",
      path: "scan.gif",
      info: null as never,
      to: "png",
      frames: ["1"],
      finished: true,
      saveTo: null,
      operationId: "op-1",
      cancelRequested: false,
      results: [outcome(0, "1", true, { outputPath: "1.png" })],
    });
    expect(rows).toEqual([
      {
        input: "1",
        status: "done",
        outputPath: "1.png",
        error: null,
        document: null,
      },
    ]);
  });

  it("in progress: frames stay converting until their outcome lands", () => {
    const rows = fanoutRows({
      name: "frames",
      path: "scan.gif",
      info: null as never,
      to: "png",
      frames: ["1", "2"],
      finished: false,
      saveTo: null,
      operationId: "op-1",
      cancelRequested: false,
      results: [outcome(1, "2", false, { error })],
    });
    expect(rows).toEqual([
      {
        input: "1",
        status: "converting",
        outputPath: null,
        error: null,
        document: null,
      },
      { input: "2", status: "failed", outputPath: null, error, document: null },
    ]);
  });
});

describe("outcomeToRow", () => {
  it("maps a success to done with its output path", () => {
    expect(outcomeToRow(outcome(0, "a.csv", true, { outputPath: "a.parquet" }))).toEqual(
      {
        input: "a.csv",
        status: "done",
        outputPath: "a.parquet",
        error: null,
        document: null,
      },
    );
  });

  it("maps a failure to failed with its error, and normalizes a missing output path", () => {
    expect(outcomeToRow(outcome(0, "a.csv", false, { error }))).toEqual({
      input: "a.csv",
      status: "failed",
      outputPath: null,
      error,
      document: null,
    });
  });

  it("maps a cancelled outcome to cancelled, not failed", () => {
    const cancelled: AppError = { kind: "cancelled", message: "cancelled", fields: { stage: "queue" } };
    expect(outcomeToRow(outcome(1, "b.csv", false, { error: cancelled }))).toMatchObject({
      input: "b.csv",
      status: "cancelled",
      error: cancelled,
    });
  });
});

describe("sizes and durations", () => {
  const t = makeTranslator("en");

  it("says how much smaller or larger the output is, capped below 100%", () => {
    expect(sizeChange(2000, 1000, t)).toBe("50% smaller");
    expect(sizeChange(1000, 1, t)).toBe("99% smaller");
    expect(sizeChange(1000, 12500, t)).toBe("1,150% larger");
    expect(sizeChange(1000, 1001, t)).toBeNull();
    expect(sizeChange(0, 10, t)).toBeNull();
  });

  it("writes a length as a clock, and one under a second with its thousandths", () => {
    expect([0, 0.0004, 0.4199, 0.9996, 1, 64.4, 3871].map(clockText)).toEqual(["0:00", "0:00", "0:00.420", "0:01", "0:01", "1:04", "1:04:31"]);
  });

  it("rounds a duration to seconds or minutes", () => {
    expect(durationText(400, t)).toBe("under a second");
    expect(durationText(1400, t)).toBe("1 second");
    expect(durationText(42_000, t)).toBe("42 seconds");
    expect(durationText(150_000, t)).toBe("3 minutes");
  });

  it("carries a finished file's written size into its row", () => {
    expect(outcomeToRow(outcome(0, "a.csv", true, { outputBytes: 4 }))).toMatchObject({ outputBytes: 4 });
  });

  it("mirrors the size arrow in Arabic", () => {
    const ar = makeTranslator("ar");
    expect(ar("sizeTransition", { from: "12 B", to: "735 B" })).toBe("\u206612 B\u2069 ← \u2066735 B\u2069");
    expect(makeTranslator("en")("sizeTransition", { from: "12 B", to: "735 B" })).toBe("12 B → 735 B");
    expect(ar("dialogFilterName")).not.toBe(makeTranslator("en")("dialogFilterName"));
  });
});

describe("formatBytes", () => {
  it("stays in bytes below 1 KiB", () => {
    expect(formatBytes(0, "en")).toBe("0 B");
    expect(formatBytes(1, "en")).toBe("1 B");
    expect(formatBytes(1023, "en")).toBe("1023 B");
  });

  it("scales to KB, MB, GB and TB at each 1024 step", () => {
    expect(formatBytes(1024, "en")).toBe("1.0 KB");
    expect(formatBytes(1536, "en")).toBe("1.5 KB");
    expect(formatBytes(1024 * 1024, "en")).toBe("1.0 MB");
    expect(formatBytes(1.5 * 1024 * 1024, "en")).toBe("1.5 MB");
    expect(formatBytes(1024 ** 3, "en")).toBe("1.0 GB");
    expect(formatBytes(1024 ** 4, "en")).toBe("1.0 TB");
  });

  it("promotes a value that rounds to 1024 to the next unit", () => {
    expect(formatBytes(1048524, "en")).toBe("1023.9 KB");
    expect(formatBytes(1048525, "en")).toBe("1.0 MB");
    expect(formatBytes(1048575, "en")).toBe("1.0 MB");
    expect(formatBytes(1073689395, "en")).toBe("1023.9 MB");
    expect(formatBytes(1073689396, "en")).toBe("1.0 GB");
    expect(formatBytes(1073741823, "en")).toBe("1.0 GB");
    expect(formatBytes(1099457940000, "en")).toBe("1023.9 GB");
    expect(formatBytes(1099457940686, "en")).toBe("1.0 TB");
    expect(formatBytes(1099511627775, "en")).toBe("1.0 TB");
  });
});

describe("formatBytes by language", () => {
  it("uses the decimal separator and unit labels of the language", () => {
    expect(formatBytes(1536, "en")).toBe("1.5 KB");
    expect(formatBytes(1536, "fr")).toBe("1,5 ko");
    expect(formatBytes(1536, "es")).toBe("1,5 KB");
    expect(formatBytes(1536, "ar")).toBe(`\u2066${new Intl.NumberFormat("ar-u-nu-latn", { minimumFractionDigits: 1 }).format(1.5)} KB\u2069`);
    expect(formatBytes(1023, "fr")).toBe("1023 o");
    expect(formatBytes(1048524, "fr")).toBe("1023,9 ko");
  });

  it("uses localized size units for every unit step in each language", () => {
    const arNum = (value: number) => new Intl.NumberFormat("ar-u-nu-latn", { minimumFractionDigits: 1, maximumFractionDigits: 1, useGrouping: false }).format(value);

    expect(formatBytes(512, "en")).toBe("512 B");
    expect(formatBytes(1536, "en")).toBe("1.5 KB");
    expect(formatBytes(1.5 * 1024 ** 2, "en")).toBe("1.5 MB");
    expect(formatBytes(1.5 * 1024 ** 3, "en")).toBe("1.5 GB");
    expect(formatBytes(1.5 * 1024 ** 4, "en")).toBe("1.5 TB");

    expect(formatBytes(512, "fr")).toBe("512 o");
    expect(formatBytes(1536, "fr")).toBe("1,5 ko");
    expect(formatBytes(1.5 * 1024 ** 2, "fr")).toBe("1,5 Mo");
    expect(formatBytes(1.5 * 1024 ** 3, "fr")).toBe("1,5 Go");
    expect(formatBytes(1.5 * 1024 ** 4, "fr")).toBe("1,5 To");

    expect(formatBytes(512, "es")).toBe("512 B");
    expect(formatBytes(1536, "es")).toBe("1,5 KB");
    expect(formatBytes(1.5 * 1024 ** 2, "es")).toBe("1,5 MB");
    expect(formatBytes(1.5 * 1024 ** 3, "es")).toBe("1,5 GB");
    expect(formatBytes(1.5 * 1024 ** 4, "es")).toBe("1,5 TB");

    expect(formatBytes(512, "ar")).toBe("\u2066512 B\u2069");
    expect(formatBytes(1536, "ar")).toBe(`\u2066${arNum(1.5)} KB\u2069`);
    expect(formatBytes(1.5 * 1024 ** 2, "ar")).toBe(`\u2066${arNum(1.5)} MB\u2069`);
    expect(formatBytes(1.5 * 1024 ** 3, "ar")).toBe(`\u2066${arNum(1.5)} GB\u2069`);
    expect(formatBytes(1.5 * 1024 ** 4, "ar")).toBe(`\u2066${arNum(1.5)} TB\u2069`);

    const fr = makeTranslator("fr");
    expect(fr("sizeTransition", { from: formatBytes(15 * 1024 ** 2, "fr"), to: formatBytes(1.5 * 1024 ** 2, "fr") })).toBe("15,0 Mo → 1,5 Mo");
    expect(fr("sizeTransition", { from: formatBytes(1024, "fr"), to: formatBytes(512, "fr") })).toBe("1,0 ko → 512 o");
  });

  it("isolates each Arabic size as one left-to-right run and no other language's", () => {
    const arNum = new Intl.NumberFormat("ar-u-nu-latn", { minimumFractionDigits: 1 }).format(47.1);
    expect(formatBytes(500, "ar")).toBe("\u2066500 B\u2069");
    expect(formatBytes(47.1 * 1024, "ar")).toBe(`\u2066${arNum} KB\u2069`);
    for (const lang of ["en", "es", "fr"] as const) {
      expect(formatBytes(500, lang)).not.toMatch(/[\u2066-\u2069]/);
      expect(formatBytes(47.1 * 1024, lang)).not.toMatch(/[\u2066-\u2069]/);
    }
    const ar = makeTranslator("ar");
    expect(ar("sizeTransition", { from: formatBytes(12, "ar"), to: formatBytes(735, "ar") })).toBe(
      "\u2066\u206612 B\u2069\u2069 ← \u2066\u2066735 B\u2069\u2069",
    );
  });
});

describe("baseName", () => {
  it("keeps only the part after the last path separator", () => {
    expect(baseName("report.csv")).toBe("report.csv");
    expect(baseName("dir/report.csv")).toBe("report.csv");
    expect(baseName("a/b/c/report.csv")).toBe("report.csv");
    expect(baseName("C:\\data\\report.csv")).toBe("report.csv");
  });

  it("returns the whole string when there is no separator", () => {
    expect(baseName("report.csv")).toBe("report.csv");
    expect(baseName("")).toBe("");
  });
});

describe("dialectArgs", () => {
  it("sends empty markers as null, preserving the engine defaults", () => {
    expect(
      dialectArgs({
        encoding: "",
        delimiter: "",
        quote: "",
        escape: "",
        comment: "",
        fixedWidths: "",
        noHeader: false,
        allStrings: false,
      }),
    ).toEqual({
      delimiter: null,
      quote: null,
      escape: null,
      comment: null,
      fixedWidths: null,
      noHeader: false,
      allStrings: false,
    });
  });

  it("sends a fixed-width layout as typed and a blank one as null", () => {
    expect(dialectArgs({ ...NO_DIALECT, fixedWidths: "1-10,11-15" }).fixedWidths).toBe("1-10,11-15");
    expect(dialectArgs({ ...NO_DIALECT, fixedWidths: "  " }).fixedWidths).toBeNull();
  });

  it("passes real markers and both flags straight through", () => {
    expect(
      dialectArgs({
        encoding: "windows-1252",
        delimiter: ";",
        quote: "'",
        escape: "\\",
        comment: "#",
        fixedWidths: "",
        noHeader: true,
        allStrings: true,
      }),
    ).toEqual({
      encoding: "windows-1252",
      delimiter: ";",
      quote: "'",
      escape: "\\",
      comment: "#",
      fixedWidths: null,
      noHeader: true,
      allStrings: true,
    });
  });
});

describe("isBusy", () => {
  const phase = (p: object) => p as Phase;
  it.each([
    ["idle", phase({ name: "idle" }), false],
    ["ready", phase({ name: "ready" }), false],
    ["done", phase({ name: "done" }), false],
    ["plan before start", phase({ name: "plan", started: false, finished: false }), false],
    ["finished plan", phase({ name: "plan", started: true, finished: true }), false],
    ["finished sheets", phase({ name: "sheets", finished: true }), false],
    ["finished frames", phase({ name: "frames", finished: true }), false],
    ["inspecting", phase({ name: "inspecting" }), false],
    ["converting", phase({ name: "converting" }), true],
    ["running plan", phase({ name: "plan", started: true, finished: false }), true],
    ["running sheets", phase({ name: "sheets", finished: false }), true],
    ["running frames", phase({ name: "frames", finished: false }), true],
  ])("%s is busy: %s", (_label, p, busy) => {
    expect(isBusy(p)).toBe(busy);
  });
});

describe("phaseScreen", () => {
  const phase = (p: object) => p as Phase;
  it.each([
    [phase({ name: "ready" }), "ready"],
    [phase({ name: "plan", started: false, finished: false }), "plan:false:false"],
    [phase({ name: "plan", started: true, finished: false }), "plan:true:false"],
    [phase({ name: "plan", started: true, finished: true }), "plan:true:true"],
    [phase({ name: "sheets", finished: false }), "sheets:false"],
    [phase({ name: "frames", finished: true }), "frames:true"],
    [phase({ name: "past", entry: { id: "gui-1" } }), "past:gui-1"],
  ])("names the screen %#", (p, screen) => {
    expect(phaseScreen(p)).toBe(screen);
  });
});

describe("outcomeToRow — skipped sheets", () => {
  it("maps a skipped outcome to a skipped row and keeps its reason", () => {
    const error = { kind: "empty-input", message: "empty", fields: {} };
    const row = outcomeToRow(outcome(1, "Sheet2", false, { skipped: true, error }));
    expect(row.status).toBe("skipped");
    expect(row.error).toEqual(error);
  });

  it("still maps an unskipped failure to failed", () => {
    expect(outcomeToRow(outcome(1, "Sheet2", false)).status).toBe("failed");
  });
});

describe("baseName on POSIX and Windows paths", () => {
  it("keeps a backslash that belongs to a POSIX file name", () => {
    expect(baseName("/home/u/back\\slash.csv")).toBe("back\\slash.csv");
    expect(baseName("/home/u/x.csv\\y")).toBe("x.csv\\y");
    expect(baseName("a\\\\b.csv")).toBe("a\\\\b.csv");
  });

  it("splits on both separators for drive-letter and UNC paths", () => {
    expect(baseName("C:/data\\report.csv")).toBe("report.csv");
    expect(baseName("C:\\data/report.csv")).toBe("report.csv");
    expect(baseName("D:\\report.csv")).toBe("report.csv");
    expect(baseName("\\\\server\\share\\report.csv")).toBe("report.csv");
  });
});

describe("slideLabels", () => {
  it("pads to three digits, and to the width of a larger count", () => {
    expect(slideLabels(3)).toEqual(["001", "002", "003"]);
    expect(slideLabels(1000).slice(-1)).toEqual(["1000"]);
    expect(slideLabels(1000)[0]).toBe("0001");
  });
});
