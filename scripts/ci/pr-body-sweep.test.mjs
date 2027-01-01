import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { check } from "./pr-body-check.mjs";

const HEAD = "7224ced354aabd7466efda198d866eac7003e83f";

function tree(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "sweep-body-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.writeFileSync(path.join(dir, "a.txt"), "alpha beta\nlimit < 4096\nlimit < 4096 and limit < 4096\n");
  return dir;
}

const entry = (id, verdict, extra = {}) => ({ id, file: "a.txt", from: "alpha", to: "ALPHA", command: "node t.mjs", verdict, ...extra });
const row = (id, verdict, note = "-") => `| ${id} | a.txt | \`alpha\` → \`ALPHA\` | ${verdict} | ${note} |`;

function sweepBody({ entries, rows, prose = "", removed = "" }) {
  return [
    "## Mutation table",
    "",
    prose,
    removed,
    "| id | file | change | verdict | failing tests |",
    "| --- | --- | --- | --- | --- |",
    ...rows,
    "",
    "```mutation-sweep-v1",
    JSON.stringify(entries),
    "```",
    "",
  ].join("\n");
}

function defects(body, root) {
  return check(body, { head: HEAD, root }).filter((line) => /^mutation [A-Za-z0-9_-]+:|^mutation table has|^mutation-sweep-v1|^body says/.test(line));
}

test("a body without a block gets no sweep defect", (t) => {
  assert.deepEqual(defects("| 1 | killed |\n", tree(t)), []);
});

test("a consistent block passes", (t) => {
  const body = sweepBody({ entries: [entry("M1", "killed"), entry("M2", "survived")], rows: [row("M1", "killed"), row("M2", "survived: equivalent for empty input")], prose: "1 killed and 1 survived." });
  assert.deepEqual(defects(body, tree(t)), []);
});

test("an invalid, compile-error, timeout or error row is a defect", (t) => {
  for (const verdict of ["invalid", "compile-error", "timeout", "error: spawn"]) {
    const body = sweepBody({ entries: [entry("M1", "killed"), entry("M2", verdict)], rows: [row("M1", "killed")] });
    assert.deepEqual(defects(body, tree(t)), [`mutation M2: verdict is ${verdict} in the mutation-sweep-v1 block; fix the mutant or list the id in a Removed mutants: line`]);
  }
});

test("a Removed mutants line lists the ids that may be non-killing", (t) => {
  const body = sweepBody({ entries: [entry("M1", "killed"), entry("M2", "compile-error")], rows: [row("M1", "killed")], removed: "Removed mutants: `M2`" });
  assert.deepEqual(defects(body, tree(t)), []);
});

test("a from text that does not occur at the stated line is a defect", (t) => {
  const missing = sweepBody({ entries: [entry("M1", "killed", { from: "x".repeat(60), line: 2 })], rows: [row("M1", "killed")] });
  assert.deepEqual(defects(missing, tree(t)), [`mutation M1: '${"x".repeat(40)}' not found in a.txt:2 at the PR head`]);
  const wrongLine = sweepBody({ entries: [entry("M1", "killed", { line: 2 })], rows: [row("M1", "killed")] });
  assert.deepEqual(defects(wrongLine, tree(t)), ["mutation M1: 'alpha' not found in a.txt:2 at the PR head"]);
});

test("a from text found twice is a defect, once is not", (t) => {
  const dir = tree(t);
  const twice = sweepBody({ entries: [entry("M1", "killed", { from: "limit <", line: 3 })], rows: [row("M1", "killed")] });
  assert.deepEqual(defects(twice, dir), ["mutation M1: 'limit <' occurs more than once in a.txt:3 at the PR head"]);
  const once = sweepBody({ entries: [entry("M1", "killed", { from: "limit <", line: 2 }), entry("M2", "killed", { from: "alpha" })], rows: [row("M1", "killed"), row("M2", "killed")] });
  assert.deepEqual(defects(once, dir), []);
  const file = sweepBody({ entries: [entry("M1", "killed", { from: "limit <" })], rows: [row("M1", "killed")] });
  assert.deepEqual(defects(file, dir), ["mutation M1: 'limit <' occurs more than once in a.txt at the PR head"]);
});

test("a missing file or a path outside the root is a defect", (t) => {
  const body = sweepBody({ entries: [entry("M1", "killed", { file: "gone.txt" }), entry("M2", "killed", { file: "../escape.txt" })], rows: [row("M1", "killed"), row("M2", "killed")] });
  assert.deepEqual(defects(body, tree(t)), ["mutation M1: gone.txt does not exist at the PR head", "mutation M2: ../escape.txt does not exist at the PR head"]);
});

test("a file that exists outside the root is refused", (t) => {
  const dir = tree(t);
  const inner = path.join(dir, "inner");
  fs.mkdirSync(inner);
  const body = sweepBody({ entries: [entry("M1", "killed", { file: "../a.txt" })], rows: [row("M1", "killed")] });
  assert.deepEqual(defects(body, inner), ["mutation M1: ../a.txt does not exist at the PR head"]);
});

test("the from text is not read without a root", () => {
  const body = sweepBody({ entries: [entry("M1", "killed", { from: "nowhere" })], rows: [row("M1", "killed")] });
  assert.deepEqual(defects(body, undefined), []);
});

test("a table with a different number of rows than the block is a defect", (t) => {
  const body = sweepBody({ entries: [entry("M1", "killed"), entry("M2", "killed")], rows: [row("M1", "killed")] });
  assert.deepEqual(defects(body, tree(t)), ["mutation table has 1 killed/survived rows but the mutation-sweep-v1 block has 2 entries"]);
});

test("a count sentence that differs from the block is a defect", (t) => {
  const entries = [entry("M1", "killed"), entry("M2", "killed"), entry("M3", "survived")];
  const rows = [row("M1", "killed"), row("M2", "killed"), row("M3", "survived", "equivalent")];
  const wrong = sweepBody({ entries, rows, prose: "20 killed and 3 survivors." });
  assert.deepEqual(defects(wrong, tree(t)), ["body says 20 killed but the mutation-sweep-v1 block has 2 killed", "body says 3 survivors but the mutation-sweep-v1 block has 1 survived"]);
  const all = sweepBody({ entries, rows, prose: "all 3 killed" });
  assert.deepEqual(defects(all, tree(t)), ["body says all 3 killed but the mutation-sweep-v1 block has 2 killed and 1 survived of 3"]);
  const right = sweepBody({ entries, rows, prose: "2 killed, 1 survived." });
  assert.deepEqual(defects(right, tree(t)), []);
});

test("a survivor without an explanation or without a row is a defect", (t) => {
  const entries = [entry("M1", "survived"), entry("M2", "survived")];
  const bare = sweepBody({ entries, rows: [row("M1", "survived"), row("M2", "survived:", "—")] });
  assert.deepEqual(defects(bare, tree(t)), ["mutation M1: survived with no explanation in its table row or in a prose line naming it", "mutation M2: survived with no explanation in its table row or in a prose line naming it"]);
  const absent = sweepBody({ entries: [entry("M1", "survived"), entry("M2", "killed")], rows: [row("M2", "killed"), row("M3", "killed")] });
  assert.deepEqual(defects(absent, tree(t)), ["mutation M1: survived but no table row names it"]);
});

test("a prose line naming the survivor explains it", (t) => {
  const named = sweepBody({ entries: [entry("M1", "survived")], rows: [row("M1", "survived")], prose: "Survivor `M1` is equivalent: cfg(windows) code." });
  assert.deepEqual(defects(named, tree(t)), []);
  const other = sweepBody({ entries: [entry("M1", "survived")], rows: [row("M1", "survived")], prose: "Survivor M10 is equivalent." });
  assert.deepEqual(defects(other, tree(t)), ["mutation M1: survived with no explanation in its table row or in a prose line naming it"]);
});

test("an explanation after an empty later cell counts", (t) => {
  const body = sweepBody({ entries: [entry("M1", "survived")], rows: ["| M1 | a.txt | `alpha` → `ALPHA` | survived | - | equivalent: same output |"] });
  assert.deepEqual(defects(body, tree(t)), []);
});

test("an explanation in a later cell counts", (t) => {
  const body = sweepBody({ entries: [entry("M1", "survived")], rows: [row("M1", "survived", "equivalent: same output for empty input")] });
  assert.deepEqual(defects(body, tree(t)), []);
});

test("a block that is not an array of entries is a defect", (t) => {
  const body = "## Mutation table\n\n```mutation-sweep-v1\n{\"id\":\"M1\"}\n```\n";
  assert.deepEqual(defects(body, tree(t)), ["mutation-sweep-v1 block is not a JSON array of entries with id, file, from and verdict"]);
  assert.deepEqual(defects("```mutation-sweep-v1\nnot json\n```\n", tree(t)), ["mutation-sweep-v1 block is not a JSON array of entries with id, file, from and verdict"]);
});

test("a table in another section than the block is still compared", (t) => {
  const body = `## Table\n\n${row("M1", "killed")}\n${row("M2", "killed")}\n\n## Block\n\n\`\`\`mutation-sweep-v1\n${JSON.stringify([entry("M1", "killed")])}\n\`\`\`\n`;
  assert.deepEqual(defects(body, tree(t)), ["mutation table has 2 killed/survived rows but the mutation-sweep-v1 block has 1 entries"]);
});

test("a count sentence that understates the block is a defect", (t) => {
  const entries = [entry("M1", "killed"), entry("M2", "killed"), entry("M3", "survived"), entry("M4", "survived")];
  const rows = [row("M1", "killed"), row("M2", "killed"), row("M3", "survived", "equivalent"), row("M4", "survived", "equivalent")];
  const body = sweepBody({ entries, rows, prose: "1 killed and 1 survived." });
  assert.deepEqual(defects(body, tree(t)), ["body says 1 killed but the mutation-sweep-v1 block has 2 killed", "body says 1 survived but the mutation-sweep-v1 block has 2 survived"]);
});

test("a survivor does not borrow the row of an id that contains its id", (t) => {
  const entries = [entry("M10", "survived"), entry("M1", "survived")];
  const rows = [row("M10", "survived", "equivalent"), row("M1", "survived")];
  assert.deepEqual(defects(sweepBody({ entries, rows }), tree(t)), ["mutation M1: survived with no explanation in its table row or in a prose line naming it"]);
});

test("text in a table row that looks like a count is not a claim", (t) => {
  const body = sweepBody({ entries: [entry("M1", "killed")], rows: ["| M1 | a.txt | `3 killed` → `2 survived` | killed | - |"] });
  assert.deepEqual(defects(body, tree(t)), []);
});

test("an inline triple backtick in prose does not hide the lines after it", (t) => {
  const body = sweepBody({ entries: [entry("M1", "killed")], rows: [row("M1", "killed")], prose: "write ```x``` inline\n20 killed" });
  assert.deepEqual(defects(body, tree(t)), ["body says 20 killed but the mutation-sweep-v1 block has 1 killed"]);
});

test("a body that starts with the table and has no heading keeps its first row", (t) => {
  const body = [row("M1", "killed"), row("M2", "killed"), "", "```mutation-sweep-v1", JSON.stringify([entry("M1", "killed"), entry("M2", "killed")]), "```", ""].join("\n");
  assert.deepEqual(defects(body, tree(t)), []);
});

test("an id with underscores matches its table row, the Removed line and a prose line", (t) => {
  const rowOf = (id) => `| ${id} | a.txt | \`alpha\` → \`ALPHA\` | survived | - |`;
  const bare = sweepBody({ entries: [entry("seen_false", "survived")], rows: [rowOf("seen_false")] });
  assert.deepEqual(defects(bare, tree(t)), ["mutation seen_false: survived with no explanation in its table row or in a prose line naming it"]);
  const prose = sweepBody({ entries: [entry("seen_false", "survived")], rows: [rowOf("seen_false")], prose: "Survivor `seen_false` is equivalent." });
  assert.deepEqual(defects(prose, tree(t)), []);
  const removed = sweepBody({ entries: [entry("seen_false", "compile-error")], rows: [], removed: "Removed mutants: `seen_false`" });
  assert.deepEqual(defects(removed, tree(t)), []);
});

test("an emphasised id still matches its row and the Removed line", (t) => {
  const rows = ["| _M1_ | a.txt | `alpha` → `ALPHA` | survived | - |", "| **M2** | a.txt | `alpha` → `ALPHA` | survived: equivalent | - |"];
  const body = sweepBody({ entries: [entry("M1", "survived"), entry("M2", "survived")], rows });
  assert.deepEqual(defects(body, tree(t)), ["mutation M1: survived with no explanation in its table row or in a prose line naming it"]);
  const removed = sweepBody({ entries: [entry("M3", "invalid")], rows: [], removed: "Removed mutants: **M3**, _M4_" });
  assert.deepEqual(defects(removed, tree(t)), []);
});

test("a not run row whose change text quotes the word killed is not a verdict row", (t) => {
  const body = `## Mutation table\n\n| M1 | a.txt | \`verdict === "killed"\` → \`true\` | not run | - |\n\n\`\`\`mutation-sweep-v1\n${JSON.stringify([entry("M1", "not run")])}\n\`\`\`\n`;
  assert.deepEqual(check(body, { head: HEAD, root: tree(t), evidence: false }).filter((line) => line.startsWith("mutation")), []);
});

test("an emphasised verdict cell still counts, and an escaped pipe before the word does not", (t) => {
  const block = (verdict) => "```mutation-sweep-v1\n" + JSON.stringify([entry("M1", verdict)]) + "\n```\n";
  const table = (cells) => check("## Mutation table\n\n| M1 | a.txt | " + cells + " |\n\n" + block(cells.includes("not run") ? "not run" : "killed"), { head: HEAD, root: tree(t), evidence: false }).filter((line) => line.startsWith("mutation table"));
  assert.deepEqual(table("`alpha` → `ALPHA` | **killed** | -"), []);
  assert.deepEqual(table("`x \\|\\| killed` | not run | -"), []);
});
