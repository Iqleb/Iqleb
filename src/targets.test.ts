import { describe, expect, it } from "vitest";
import { ALL_TARGETS, TARGETS, USUAL_TARGETS } from "./formats.generated";
import { makeTranslator } from "./i18n";
import { XLSX_MAX_DATA_ROWS } from "./messages";
import { parseRoutes, proposable, proposeTarget, targetTitle, usualTarget, type Routes } from "./targets";
import { inspection } from "./testing/inspection";

const t = makeTranslator("en");
const csv = ["parquet", "xlsx", "json"];
const remembered: Routes = { csv: { to: "parquet", updatedAt: 1 } };

describe("usual target table", () => {
  it("names an offered target that leaves the format, for every row", () => {
    for (const [format, usual] of Object.entries(USUAL_TARGETS)) {
      expect(ALL_TARGETS, format).toContain(usual.to);
      expect(TARGETS[format] ?? ALL_TARGETS, format).toContain(usual.to);
    }
    expect(usualTarget("csv")).toEqual({ to: "xlsx", beta: false });
    expect(usualTarget("xlsx")).toEqual({ to: "csv", beta: false });
    expect(usualTarget("constructor")).toBeUndefined();
  });
});

describe("proposed target", () => {
  it("prefers the remembered route, then the old single target, then the usual counterpart", () => {
    expect(proposeTarget("csv", csv, remembered, "json")).toBe("parquet");
    expect(proposeTarget("csv", csv, {}, "json")).toBe("json");
    expect(proposeTarget("csv", csv, {})).toBe("xlsx");
  });

  it("keeps the times of subtitles", () => {
    expect(proposeTarget("srt", TARGETS.srt, {})).toBe("vtt");
    expect(proposeTarget("vtt", TARGETS.vtt, {})).toBe("srt");
  });

  it("asks for a format for a single video", () => {
    expect(proposeTarget("mp4", TARGETS.mp4, {})).toBe("");
    expect(proposeTarget("mov", TARGETS.mov, {})).toBe("");
  });

  it("skips what the file does not offer", () => {
    expect(proposeTarget("csv", ["xlsx", "json"], remembered)).toBe("xlsx");
    expect(proposeTarget("csv", ["json"], remembered, "avro")).toBe("");
  });

  it("proposes nothing when the usual counterpart is beta or missing", () => {
    const beta = Object.entries(USUAL_TARGETS).find(([, usual]) => usual.beta);
    expect(beta).toBeDefined();
    expect(proposeTarget(beta![0], [beta![1].to], {})).toBe("");
    expect(proposeTarget("unknown", ["csv"], {})).toBe("");
  });
});

describe("a file with more rows than a sheet holds", () => {
  const offered = ["xlsx", "csv", "json"];
  const rows = XLSX_MAX_DATA_ROWS + 1;

  it("proposes CSV only above the limit and only when the count is known", () => {
    expect(proposeTarget("parquet", offered, {}, null, rows)).toBe("csv");
    expect(proposeTarget("parquet", offered, {}, null, XLSX_MAX_DATA_ROWS)).toBe("xlsx");
    expect(proposeTarget("parquet", offered, {}, null, null)).toBe("xlsx");
  });

  it("keeps a remembered target and the usual one of a format that never proposes Excel", () => {
    expect(proposeTarget("parquet", offered, { parquet: { to: "xlsx", updatedAt: 1 } }, null, rows)).toBe("xlsx");
    expect(usualTarget("docx", rows)).toEqual(usualTarget("docx"));
    expect(proposeTarget("xpt", offered, {}, null, rows)).toBe("");
  });

  it("says why in the tooltip", () => {
    expect(targetTitle("parquet", "csv", offered, {}, t, rows)).toBe("Excel holds up to 1,048,575 rows. This file has 1,048,576.");
    expect(targetTitle("parquet", "csv", offered, { parquet: { to: "csv", updatedAt: 1 } }, t, rows)).toBe("Remembered for Parquet");
  });
});

describe("target tooltip", () => {
  it("does not name a remembered table target for a PDF without a table", () => {
    const pdf = (tables: number) =>
      inspection({ format: "pdf", pdf: { pages: 1, positionedText: 4, tables, images: 0, imageFallbackPages: 0, textPreview: "", diagnostics: [] } });
    const title = (target: string, tables: number) =>
      targetTitle("pdf", target, proposable(pdf(tables), TARGETS.pdf), { pdf: { to: "xlsx", updatedAt: 1 } }, t);
    expect(title("docx", 0)).toBe("Proposed: PDF’s usual counterpart");
    expect(title("xlsx", 0)).toBe("You chose XLSX. PDF’s usual counterpart is DOCX.");
    expect(title("xlsx", 1)).toBe("Remembered for PDF");
  });

  it("has three forms for a chosen target", () => {
    expect(targetTitle("csv", "parquet", csv, remembered, t)).toBe("Remembered for CSV");
    expect(targetTitle("csv", "xlsx", csv, {}, t)).toBe("Proposed: CSV’s usual counterpart");
    expect(targetTitle("csv", "json", csv, {}, t)).toBe("You chose JSON. CSV’s usual counterpart is XLSX.");
    expect(targetTitle("csv", "json", csv, remembered, t)).toBe("You chose JSON. Parquet is remembered for CSV.");
  });

  it("lists the offered formats when nothing can be proposed", () => {
    expect(targetTitle("unknown", "", ["csv", "json"], {}, t)).toBe(
      "CSV, JSON. UNKNOWN has no usual format, so none is proposed.",
    );
  });
});

describe("stored routes", () => {
  it("keeps well-formed rows and drops the rest", () => {
    expect(
      parseRoutes({ csv: { to: "xlsx", updatedAt: 5, extra: true }, png: { to: 3, updatedAt: 1 }, pdf: null, md: "docx" }),
    ).toEqual({ csv: { to: "xlsx", updatedAt: 5 } });
    expect(parseRoutes(undefined)).toEqual({});
    expect(parseRoutes("routes")).toEqual({});
  });
});
