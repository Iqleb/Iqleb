import { describe, expect, it } from "vitest";
import type { NoteDetail } from "../../ipc.generated";
import { NO_TYPES, chooseType, declaredFallbacks, declaredRequest, modeReadAs, pruneTypes, readAsOf } from "./readAs";

const guessed = [
  { name: "id", type: "integer" as const },
  { name: "city", type: "string" as const },
];

describe("the mode's type of a column", () => {
  it("is text when every column is read as text and the guess otherwise", () => {
    expect(modeReadAs(true, guessed, "id")).toBe("text");
    expect(modeReadAs(false, guessed, "id")).toBe("int64");
    expect(modeReadAs(false, guessed, "city")).toBe("text");
    expect(modeReadAs(false, null, "id")).toBeNull();
    expect(readAsOf("timestamp")).toBe("timestamp");
    expect(readAsOf("binary")).toBeNull();
  });
});

describe("choosing a column's type", () => {
  it("adds a column whose type differs from the mode's and replaces an earlier choice", () => {
    const one = chooseType(NO_TYPES, "id", "text", "int64");
    expect(one).toEqual([{ name: "id", readAs: "text" }]);
    expect(chooseType(one, "id", "date32", "int64")).toEqual([{ name: "id", readAs: "date32" }]);
  });

  it("drops a column returned to the mode's type and keeps the others", () => {
    const two = [
      { name: "id", readAs: "text" as const },
      { name: "city", readAs: "date32" as const },
    ];
    expect(chooseType(two, "id", "int64", "int64")).toEqual([{ name: "city", readAs: "date32" }]);
    expect(chooseType([two[0]], "id", "int64", "int64")).toBe(NO_TYPES);
  });

  it("returns the same list when nothing changes", () => {
    const one = [{ name: "id", readAs: "text" as const }];
    expect(chooseType(one, "id", "text", "int64")).toBe(one);
    expect(chooseType(NO_TYPES, "id", "int64", "int64")).toBe(NO_TYPES);
    const other = [{ name: "city", readAs: "date32" as const }];
    expect(chooseType(other, "id", "int64", "int64")).toBe(other);
  });
});

describe("pruning choices", () => {
  it("drops the entries naming a column that no longer exists", () => {
    const two = [
      { name: "id", readAs: "text" as const },
      { name: "gone", readAs: "date32" as const },
    ];
    expect(pruneTypes(two, ["id", "city"])).toEqual([two[0]]);
    expect(pruneTypes(two, ["id", "gone"])).toBe(two);
    expect(pruneTypes(two, ["city"])).toBe(NO_TYPES);
  });
});

describe("the list sent to the engine", () => {
  it("is exactly the hand-set list while types are detected", () => {
    const hand = [{ name: "id", readAs: "text" as const }];
    expect(declaredRequest(false, hand, ["id", "city"])).toEqual({ allStrings: false, columnTypes: hand });
    expect(declaredRequest(true, NO_TYPES, ["id", "city"])).toEqual({ allStrings: true, columnTypes: [] });
  });

  it("names every other column as text when every column is read as text and one is set by hand", () => {
    expect(declaredRequest(true, [{ name: "id", readAs: "int64" }], ["id", "city", "paid"])).toEqual({
      allStrings: false,
      columnTypes: [
        { name: "id", readAs: "int64" },
        { name: "city", readAs: "text" },
        { name: "paid", readAs: "text" },
      ],
    });
  });
});

describe("the engine's declared-type fallbacks", () => {
  it("names each column with the requested type and the first line that does not fit", () => {
    const details = [
      { kind: "declaredTypeFallback", key: "Int64", columns: ["qty"], count: 4 },
      { kind: "declaredTypeFallback", key: "Timestamp(us)", columns: ["when"], count: null },
      { kind: "declaredTypeFallback", key: "Unknown", columns: ["x"], count: 1 },
      { kind: "readAsText", key: null, columns: ["id"], count: 1 },
      { kind: "typeRecovery", key: "Int64", columns: ["z"], count: 2 },
    ] as unknown as NoteDetail[];
    expect(declaredFallbacks(details)).toEqual([
      { column: "qty", readAs: "int64", line: 4 },
      { column: "when", readAs: "timestamp", line: null },
    ]);
  });
});
