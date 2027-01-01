import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { runSync, SOURCE, workspace as files } from "./mutation-sweep-fixture.mjs";

const CHECK = "grep -q alpha src.txt";

const workspace = (t) => files(t, { "src.txt": SOURCE });
const entry = (id, from, verdict) => ({ id, file: "src.txt", from, to: "gamma", command: CHECK, verdict });
const body = (entries) => `## Mutants\n\n\`\`\`mutation-sweep-v1\n${JSON.stringify(entries)}\n\`\`\`\n`;

function verify(ws, text, args = []) {
  const file = path.join(ws.dir, "body.md");
  fs.writeFileSync(file, text);
  const result = runSync(ws, ["--verify-body", file, ...args]);
  assert.equal(fs.readFileSync(path.join(ws.root, "src.txt"), "utf8"), SOURCE);
  return result;
}

describe("mutation-sweep --verify-body", () => {
  test("prints MATCH and exits 0 when every claimed verdict reproduces", (t) => {
    const ws = workspace(t);
    const result = verify(ws, body([entry("m1", "alpha", "killed"), entry("m2", "beta", "survived")]));
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout, "m1: MATCH\nm2: MATCH\n");
  });

  test("prints DIFFERENT with both verdicts and exits 1", (t) => {
    const ws = workspace(t);
    const result = verify(ws, body([entry("m1", "alpha", "killed"), entry("m2", "beta", "killed")]));
    assert.equal(result.status, 1, result.stderr);
    assert.equal(result.stdout, "m1: MATCH\nm2: DIFFERENT (claimed killed, got survived)\n");
  });

  test("--only re-runs just the named ids", (t) => {
    const ws = workspace(t);
    const result = verify(ws, body([entry("m1", "alpha", "killed"), entry("m2", "beta", "killed")]), ["--only", "m1"]);
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout, "m1: MATCH\n");
  });

  test("exits 2 when the body has no block", (t) => {
    const ws = workspace(t);
    const result = verify(ws, "## Mutants\n\nnothing here\n");
    assert.equal(result.status, 2);
    assert.match(result.stderr, /no mutation-sweep-v1 block/);
    assert.equal(result.stdout, "");
  });

  test("exits 2 when the block is malformed", (t) => {
    const ws = workspace(t);
    const cases = ["```mutation-sweep-v1\n{not json\n```\n", "```mutation-sweep-v1\n{}\n```\n", "```mutation-sweep-v1\n[]\n```\n", body([{ id: "m1", file: "src.txt", from: "alpha", to: "gamma", command: CHECK }])];
    for (const text of cases) {
      const result = verify(ws, text);
      assert.equal(result.status, 2, result.stdout);
      assert.match(result.stderr, /not a JSON array of entries/);
    }
  });
});
