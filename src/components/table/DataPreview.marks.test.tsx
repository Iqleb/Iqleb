import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { DesktopInspection } from "../../ipc.generated";
import { DataPreview, type RefusedValue } from "./DataPreview";
import { inspection } from "../../testing/inspection";

const info = inspection({
  columns: [
    { name: "id", type: "integer", arrowType: "Int64" },
    { name: "born", type: "date", arrowType: "Date32" },
    { name: "notes", type: "string", arrowType: "Utf8" },
  ] as DesktopInspection["columns"],
  sample: [
    ["1", "1985-03-02", "a"],
    ["2", "1899-12-30", "b"],
    ["3", "1899-12-30", "c"],
  ],
  statsScope: { source: "scan", rows: 3, complete: false },
});

function show(flags: [string, string][] = [], refused: RefusedValue | null = null) {
  render(<DataPreview info={info} target="xlsx" path="/d/people.csv" flags={new Map(flags)} refused={refused} />);
  return [...document.querySelectorAll<HTMLElement>(".data__col")];
}

const marks = (chip: HTMLElement) => [...chip.querySelectorAll("[data-mark]")].map((mark) => mark.getAttribute("data-mark"));
const card = (chip: HTMLElement) => document.getElementById(chip.getAttribute("aria-describedby")!)!;
const REFUSED: RefusedValue = { column: "born", value: "1899-12-30", line: "Excel dates start at 1900-01-01, so 1899-12-30 can’t be one" };

afterEach(cleanup);

describe("column marks", () => {
  it("draws no mark on a column that converts as it is", () => {
    const chips = show();
    expect(chips.flatMap(marks)).toEqual([]);
    expect(document.querySelectorAll("[data-line]")).toHaveLength(0);
    expect(document.querySelectorAll("td[data-bad]")).toHaveLength(0);
  });

  it("marks a changed column with a warning icon and says why in its card", () => {
    const chips = show([["notes", "Read as text"]]);
    expect(chips.map(marks)).toEqual([[], [], ["changed"]]);
    const mark = chips[2].querySelector("[data-mark]")!;
    expect(mark.className).toContain("icon--warning");
    expect(mark.getAttribute("aria-hidden")).toBe("true");
    const line = card(chips[2]).querySelector("[data-line]")!;
    expect(line.getAttribute("data-line")).toBe("changed");
    expect(line.textContent).toBe("Read as text");
    expect(line.querySelector(".icon--warning")!.getAttribute("aria-hidden")).toBe("true");
  });

  it("marks a refused column with a failure icon, in words too", () => {
    const chips = show([], REFUSED);
    expect(chips.map(marks)).toEqual([[], ["refused"], []]);
    expect(chips[1].querySelector("[data-mark]")!.className).toContain("icon--circle-x");
    expect(chips[1].textContent).toBe("born, Date, can’t be written to Excel");
    const line = card(chips[1]).querySelector("[data-line]")!;
    expect(line.getAttribute("data-line")).toBe("refused");
    expect(line.textContent).toBe(REFUSED.line);
  });

  it("lets the refusal take the place of a change note on the same column", () => {
    const chips = show([["born", "Read as text"]], REFUSED);
    expect(marks(chips[1])).toEqual(["refused"]);
    expect([...card(chips[1]).querySelectorAll("[data-line]")].map((line) => line.getAttribute("data-line"))).toEqual(["refused"]);
  });

  it("marks every shown cell that holds the refused value, and says so in hidden text", () => {
    show([], REFUSED);
    const bad = [...document.querySelectorAll("td[data-bad]")];
    expect(bad).toHaveLength(2);
    for (const cell of bad) {
      expect(cell.getAttribute("data-type")).toBe("date");
      expect(cell.textContent).toBe("1899-12-30, a date Excel can’t hold");
      expect(cell.querySelector(".visually-hidden")!.textContent).toBe(", a date Excel can’t hold");
    }
  });

  it("marks only the column when the refusal names no value", () => {
    const chips = show([], { column: "notes", line: "An Excel cell holds 32,767 characters" });
    expect(chips.map(marks)).toEqual([[], [], ["refused"]]);
    expect(document.querySelectorAll("td[data-bad]")).toHaveLength(0);
  });

  it("marks nothing when the refused column is not in the table", () => {
    const chips = show([], { column: "missing", value: "1", line: "x" });
    expect(chips.flatMap(marks)).toEqual([]);
    expect(document.querySelectorAll("td[data-bad]")).toHaveLength(0);
  });
});
