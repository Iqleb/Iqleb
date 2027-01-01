import { describe, expect, it } from "vitest";
import samples from "../../testing/writtenSamples.json";
import { differences, sameShape } from "./differences";

describe("differences between the stored sample and the sample as written", () => {
  it("counts the cells that differ, for each column and in all", () => {
    const stored = [
      ["129", "2024-04-03", "north"],
      ["7.5", "2024-04-04", "south"],
    ];
    const written = [
      ["129.00", "03/04/2024", "north"],
      ["7.5", "04/04/2024", "south"],
    ];
    const found = differences(stored, written);
    expect(found.columns).toEqual([1, 2, 0]);
    expect(found.total).toBe(3);
    expect(found.cells.map((row) => row.map((cell) => cell !== null))).toEqual([
      [true, true, false],
      [false, true, false],
    ]);
  });

  it.each(samples)("counts what the engine's two readings of $name differ in", ({ stored, written, columns, total }) => {
    expect(sameShape(stored, written)).toBe(true);
    expect(differences(stored, written)).toMatchObject({ columns, total });
  });

  it("keeps the shared start and strikes the trailing zeros the result does not store", () => {
    const [[cell]] = differences([["129"]], [["129.00"]]).cells;
    expect(cell).toEqual({ stored: "129", written: "129.00", same: "129", added: "", removed: ".00" });
  });

  it("shares nothing when a date was written in another order", () => {
    const [[cell]] = differences([["2024-04-03"]], [["03/04/2024"]]).cells;
    expect(cell).toEqual({ stored: "2024-04-03", written: "03/04/2024", same: "", added: "2024-04-03", removed: "03/04/2024" });
  });

  it("marks what the result adds after the shared start", () => {
    const [[cell]] = differences([["1.50"]], [["1.5"]]).cells;
    expect(cell).toMatchObject({ same: "1.5", added: "0", removed: "" });
  });

  it("reports a null and an empty text as the engine gave them, without making them equal", () => {
    const found = differences([[null, "", null, ""]], [["", null, null, ""]]);
    expect(found.total).toBe(2);
    expect(found.cells[0][0]).toEqual({ stored: null, written: "", same: "", added: "", removed: "" });
    expect(found.cells[0][1]).toEqual({ stored: "", written: null, same: "", added: "", removed: "" });
    expect(found.cells[0][2]).toBeNull();
    expect(found.cells[0][3]).toBeNull();
  });

  it("strikes the whole written value when the result stores null", () => {
    const [[cell]] = differences([[null]], [["n/a"]]).cells;
    expect(cell).toEqual({ stored: null, written: "n/a", same: "", added: "", removed: "n/a" });
  });

  it("never splits a character outside the basic plane between the shared start and the rest", () => {
    const [[cell]] = differences([["a\u{1F600}"]], [["a\u{1F601}"]]).cells;
    expect(cell).toMatchObject({ same: "a", added: "\u{1F600}", removed: "\u{1F601}" });
  });

  it("finds nothing in two equal samples and in an empty one", () => {
    expect(differences([["1", null]], [["1", null]])).toEqual({ cells: [[null, null]], columns: [0, 0], total: 0 });
    expect(differences([], [])).toEqual({ cells: [], columns: [], total: 0 });
  });

  it("tells two samples of the same shape from two that are not", () => {
    expect(sameShape([["1", "2"]], [["a", "b"]])).toBe(true);
    expect(sameShape([["1", "2"]], [["a"]])).toBe(false);
    expect(sameShape([["1"]], [["a"], ["b"]])).toBe(false);
  });
});
