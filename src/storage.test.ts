import { describe, expect, it } from "vitest";
import { storageType } from "./storage";

describe("storageType", () => {
  it("names the Parquet type each Arrow type is written as", () => {
    expect(storageType("Int16", "parquet")).toBe("INT32");
    expect(storageType("Int64", "parquet")).toBe("INT64");
    expect(storageType("UInt8", "parquet")).toBe("UINT8");
    expect(storageType("Float64", "parquet")).toBe("DOUBLE");
    expect(storageType("LargeUtf8", "parquet")).toBe("STRING");
    expect(storageType("Timestamp(µs)", "parquet")).toBe("TIMESTAMP(µs)");
    expect(storageType('Timestamp(ms, "UTC")', "parquet")).toBe("TIMESTAMP(ms, UTC)");
    expect(storageType("Decimal128(10, 2)", "parquet")).toBe("DECIMAL(10, 2)");
    expect(storageType("List(Int64)", "parquet")).toBe("LIST");
  });

  it("keeps the Arrow type for Arrow and says nothing for other targets", () => {
    expect(storageType("Utf8", "arrow")).toBe("Utf8");
    expect(storageType("Utf8", "csv")).toBeNull();
    expect(storageType(undefined, "parquet")).toBeNull();
    expect(storageType("Null", "parquet")).toBeNull();
  });
});
