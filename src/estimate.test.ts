import { describe, expect, it } from "vitest";
import { estimateSeconds, estimateText } from "./estimate";
import { makeTranslator } from "./i18n";

const t = makeTranslator("en");
const MIB = 1024 * 1024;

describe("estimateSeconds", () => {
  it("estimates only benchmarked formats converted to Parquet", () => {
    expect(estimateSeconds("a.csv", "csv", "parquet", 700 * MIB)).toBe(10);
    expect(estimateSeconds("a.xlsx", "xlsx", "parquet", 18 * MIB)).toBe(10);
    expect(estimateSeconds("a.csv", "csv", "xlsx", 700 * MIB)).toBeNull();
    expect(estimateSeconds("a.xml", "xml", "parquet", 700 * MIB)).toBeNull();
  });

  it("gives no estimate without a size or for a compressed file", () => {
    expect(estimateSeconds("a.csv", "csv", "parquet", null)).toBeNull();
    expect(estimateSeconds("a.csv.gz", "csv", "parquet", MIB)).toBeNull();
    expect(estimateSeconds("C:\data\a.json.ZST", "json", "parquet", MIB)).toBeNull();
  });
});

describe("estimateText", () => {
  it("names a band instead of a precise time", () => {
    expect(estimateText(3, t)).toBe("under 10 seconds");
    expect(estimateText(45, t)).toBe("under a minute");
    expect(estimateText(60, t)).toBe("1–2 minutes");
    expect(estimateText(200, t)).toBe("3–7 minutes");
  });

  it("groups both ends of a long estimate", () => {
    expect(estimateText(1_000_000, t)).toBe("16,667–33,334 minutes");
    expect(estimateText(1_000_000, makeTranslator("fr"))).toBe("16\u202f667–33\u202f334 minutes");
    expect(estimateText(1_000_000, makeTranslator("es"))).toBe("16.667–33.334 minutos");
  });
});
