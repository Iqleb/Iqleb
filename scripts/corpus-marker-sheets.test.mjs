import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { ALL_SHEETS, cellsMatch, convertSheet, parseRows, problemsOf, stateOf } from "./corpus/marker-sheets.mjs";

const outcome = { refused: false, crashed: false, rows: [{ a: 1 }], notes: [{ kind: "sheetChosen", columns: ["b"] }] };
const item = { id: "x", cells: [[0, "a", 1]] };
const lost = { id: "x", cells: [[0, "a", 2]] };

test("a cell is right only at its own row and column", () => {
  assert.equal(cellsMatch(outcome.rows, [[0, "a", 1]]), true);
  assert.equal(cellsMatch(outcome.rows, [[1, "a", 1]]), false);
  assert.equal(cellsMatch(outcome.rows, [[0, "a", "1"]]), false);
});

test("a long integer keeps every digit when rows are parsed", () => {
  assert.deepEqual(parseRows('{"a":9007199254740993,"b":[-9007199254740993],"c":12}\n', "jsonl"), [{ a: "#9007199254740993", b: ["#-9007199254740993"], c: 12 }]);
  assert.deepEqual(parseRows('[{"a":1.5}]', "json"), [{ a: 1.5 }]);
});

test("each item gets one state", () => {
  const read = () => "the reason";
  assert.equal(stateOf(item, outcome, read).state, "right");
  assert.equal(stateOf(lost, { ...outcome, refused: true }, read).state, "refused");
  assert.equal(stateOf({ ...lost, note: "sheetChosen" }, outcome, read).state, "noted");
  assert.equal(stateOf({ ...lost, note: "other" }, outcome, read).state, "silent");
  assert.equal(stateOf({ ...lost, note: "sheetChosen", noteColumn: "b" }, outcome, read).state, "noted");
  assert.equal(stateOf({ ...lost, note: "sheetChosen", noteColumn: "a" }, outcome, read).state, "silent");
  assert.equal(stateOf({ ...lost, doc: ["d.md", "reason"], reads: 1 }, outcome, read).state, "documented");
  assert.match(stateOf({ ...lost, doc: ["d.md", "reason"], reads: null }, outcome, read).lost, /a no longer reads as null/);
  assert.equal(stateOf({ ...lost, doc: ["d.md", "reason"] }, outcome, read).state, "documented");
  assert.match(stateOf({ ...lost, doc: ["d.md", "gone"] }, outcome, read).lost, /no longer says/);
});

test("a silent item needs an issue, and a listed one must still be silent", () => {
  const sheet = { format: "f" };
  const results = [{ item: { id: "a" }, state: "silent" }, { item: { id: "b", issue: 1 }, state: "silent" }, { item: { id: "c", issue: 2 }, state: "right" }];
  assert.deepEqual(problemsOf(sheet, outcome, results), ["f/a: silent and names no issue", "f/c: names issue #2 but is right"]);
});

test("a refusal or a crash must be declared", () => {
  assert.match(problemsOf({ format: "f" }, { ...outcome, refused: true, error: "no" }, [])[0], /refused without a declared refusal: no/);
  assert.match(problemsOf({ format: "f", refusal: "why" }, outcome, [])[0], /declares a refusal but converts/);
  assert.match(problemsOf({ format: "f" }, { ...outcome, crashed: true }, [])[0], /signal, timed out or panicked/);
});

test("a second run into a kept folder converts again", { skip: process.platform === "win32" }, (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "marker-sheets-test-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const bin = path.join(dir, "iqleb");
  const script = `#!/bin/sh
case " $* " in *" --overwrite "*) ;; *) [ ! -e "$6" ] || exit 1 ;; esac
echo '{"a":1}' > "$6"
echo '{"results":[{}]}'
`;
  fs.writeFileSync(bin, script, { mode: 0o755 });
  const sheet = { format: "f", file: "f.csv", build: () => "a\n1\n" };
  for (const run of ["first", "second"]) {
    const { refused, rows } = convertSheet(bin, sheet, dir);
    assert.deepEqual({ refused, rows }, { refused: false, rows: [{ a: 1 }] }, run);
  }
});

test("every sheet names its specification and its constructs, and every documented phrase exists", () => {
  assert.equal(new Set(ALL_SHEETS.map((sheet) => sheet.format)).size, ALL_SHEETS.length);
  for (const sheet of ALL_SHEETS) {
    assert.ok(sheet.spec, sheet.format);
    assert.equal(new Set(sheet.items.map((entry) => entry.id)).size, sheet.items.length, sheet.format);
    for (const entry of sheet.items.filter((entry) => entry.doc)) {
      assert.ok(fs.readFileSync(new URL(`../${entry.doc[0]}`, import.meta.url), "utf8").includes(entry.doc[1]), `${sheet.format}/${entry.id}`);
    }
  }
});

test("the table family has a sheet for every table format", () => {
  const formats = new Set(ALL_SHEETS.map((sheet) => sheet.format));
  for (const format of ["arrow-file", "arrow-stream", "parquet", "orc", "xls", "xlsb", "dta", "xpt", "gpkg", "shp"]) assert.ok(formats.has(format), format);
});
