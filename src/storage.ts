const PARQUET_TYPES: readonly (readonly [RegExp, string])[] = [
  [/^Boolean$/, "BOOLEAN"],
  [/^Int(8|16|32)$/, "INT32"],
  [/^Int64$/, "INT64"],
  [/^UInt(8|16|32|64)$/, "UINT$1"],
  [/^Float16$/, "FLOAT16"],
  [/^Float32$/, "FLOAT"],
  [/^Float64$/, "DOUBLE"],
  [/^(Large)?Utf8(View)?$/, "STRING"],
  [/^FixedSizeBinary.*$/, "FIXED_LEN_BYTE_ARRAY"],
  [/^(Large)?Binary(View)?$/, "BYTE_ARRAY"],
  [/^Date(32|64)$/, "DATE"],
  [/^Time(32|64).*$/, "TIME"],
  [/^Timestamp/, "TIMESTAMP"],
  [/^Decimal(32|64|128|256)/, "DECIMAL"],
  [/^(Large|FixedSize)?List.*$/, "LIST"],
  [/^Struct.*$/, "STRUCT"],
  [/^Map.*$/, "MAP"],
];

export function storageType(arrowType: string | undefined, target: string): string | null {
  if (!arrowType) return null;
  if (target === "arrow") return arrowType;
  if (target !== "parquet") return null;
  const match = PARQUET_TYPES.find(([pattern]) => pattern.test(arrowType));
  return match ? arrowType.replace(match[0], match[1]).replaceAll('"', "") : null;
}
