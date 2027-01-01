import { describe, expect, it } from "vitest";
import type { ColumnTypesDefault } from "../../columnTypes";
import { INPUT_EXTENSIONS, targetsFor } from "../../formats";
import { makeTranslator } from "../../i18n";
import type { Family, FolderPlan, PlannedFile, PlanItem } from "../../ipc.generated";
import { setParts } from "../../plan";
import { setByHand } from "../../settingsRegistry";
import { NO_DIALECT } from "../../state";
import { defaults } from "../../testing/inspection";
import { ONE_PDF, planSettingIds, readsEveryText } from "./model";

const t = makeTranslator("en");
const file = (format: string, family: Family = "tabular"): PlannedFile => ({ path: `/d/a.${format}`, rel: `a.${format}`, bytes: 1, format, family }) as PlannedFile;
const planOf = (...files: PlannedFile[]): FolderPlan => ({ root: "/d", files });
const item = (format: string, to: string): PlanItem => ({ input: `/d/a.${format}`, to }) as PlanItem;

const CHANGED = defaults({
  codec: "zstd",
  zstdLevel: "9",
  rowGroupSize: "5000",
  image: { quality: 60, lossless: true, stripMetadata: false, pngPreset: "best", svgSize: "2x" },
  pdf: { ...defaults().pdf, pageSize: "a4", marginMm: 12, orientation: "landscape", repeatHeader: false, sheets: "separate" },
  audio: { sampleRate: 16_000, channels: 1, quality: "small", flacLevel: 8, auEncoding: "mulaw" },
  dialect: { ...NO_DIALECT, encoding: "utf-8", delimiter: ";", quote: "'", escape: "\\", comment: "#", noHeader: true, allStrings: true },
  sheet: "2",
  parts: true,
  keepPartial: true,
});

describe("the settings a folder lists", () => {
  it("all have words beside Convert, for every format a folder can hold and every target", () => {
    const listed = new Set<string>();
    for (const format of INPUT_EXTENSIONS) {
      for (const family of ["tabular", "image", "audio", "subtitle"] as const) {
        for (const to of targetsFor(format)) {
          const ids = planSettingIds([item(format, to)], planOf(file(format, family)), "zstd");
          const parts = setParts(ids, CHANGED, t);
          expect(setByHand(ids, CHANGED), `${format} to ${to}`).toEqual(ids);
          expect(parts.map(({ id }) => id), `${format} to ${to}`).toEqual(ids);
          expect(parts.filter(({ text }) => !text || text.includes("undefined")), `${format} to ${to}`).toEqual([]);
          ids.forEach((id) => listed.add(id));
        }
      }
    }
    expect([...listed].sort()).toEqual([
      "auEncoding",
      "channels",
      "codec",
      "columnTypes",
      "encoding",
      "firstLine",
      "flacLevel",
      "lossless",
      "margin",
      "orientation",
      "pageSize",
      "pngPreset",
      "quality",
      "repeatHeader",
      "rowGroupSize",
      "sampleRate",
      "separator",
      "stripMetadata",
      "zstdLevel",
    ]);
  });

  it.each<[string, PlanItem[], string, boolean]>([
    ["pictures that all keep every pixel", [item("png", "webp"), item("jpeg", "png")], "lossless", true],
    ["pictures of which one becomes a JPEG", [item("png", "webp"), item("jpeg", "jpg")], "lossless", false],
    ["pictures of which one becomes a page", [item("png", "webp"), item("jpeg", "pdf")], "lossless", false],
    ["pictures joined in one PDF", [{ input: ONE_PDF, to: "pdf" } as PlanItem], "lossless", false],
    ["tables beside pictures that keep every pixel", [item("csv", "json"), item("png", "webp")], "lossless", true],
    ["tables alone", [item("csv", "json")], "lossless", false],
  ])("lists or leaves out the setting for every pixel: %s", (_, items, id, shown) => {
    const plan = planOf(file("csv"), file("png", "image"), file("jpeg", "image"));
    expect(planSettingIds(items, plan).some((setting) => setting === id)).toBe(shown);
  });

  it("lists the zstd level only while the compression is zstd", () => {
    const items = [item("csv", "parquet")];
    const plan = planOf(file("csv"));
    expect(planSettingIds(items, plan, "zstd")).toContain("zstdLevel");
    expect(planSettingIds(items, plan, "snappy")).not.toContain("zstdLevel");
  });

  it.each<[string, Family, string, boolean]>([
    ["docx", "document", "html", true],
    ["odp", "presentation", "pptx", true],
    ["docx", "document", "markdown", false],
    ["markdown", "document", "docx", false],
    ["mov", "video", "mp4", true],
    ["png", "image", "webp", false],
  ])("for %s files (%s) going to %s, camera and location data is a setting: %s", (format, family, to, offered) => {
    expect(planSettingIds([item(format, to)], planOf(file(format, family))).includes("stripMetadata")).toBe(offered);
  });
});

describe("how a folder reads its columns when no one chose it", () => {
  const plan = planOf(file("csv"), file("txt"), file("xlsx"), file("png", "image"));

  it.each<[string, PlanItem[], ColumnTypesDefault, boolean]>([
    ["every text table stays a text table", [item("csv", "tsv"), item("txt", "csv")], "byTarget", true],
    ["one text table becomes Parquet", [item("csv", "tsv"), item("txt", "parquet")], "byTarget", false],
    ["a workbook and a picture do not count", [item("csv", "tsv"), item("xlsx", "parquet"), item("png", "jpg")], "byTarget", true],
    ["the app reads all columns as text", [item("csv", "parquet")], "text", true],
    ["the app always detects types", [item("csv", "tsv")], "guessed", false],
    ["there is no text table", [item("xlsx", "csv")], "text", false],
  ])("%s", (_, items, setting, everyText) => {
    expect(readsEveryText(items, plan, setting)).toBe(everyText);
  });
});
