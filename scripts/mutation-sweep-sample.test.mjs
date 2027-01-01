import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { runSync, SOURCE, workspace as files } from "./mutation-sweep-fixture.mjs";

const KILLED = Array.from({ length: 12 }, (_, i) => `k${i + 1}`);

const workspace = (t) => files(t, { "src.txt": SOURCE });
const entry = (id, from, verdict) => ({ id, file: "src.txt", from, to: "gamma", command: "grep -q alpha src.txt", verdict });
const entries = () => [...KILLED.map((id) => entry(id, "alpha", "killed")), entry("s1", "beta", "survived"), entry("s2", "beta", "survived")];

function verify(ws, args) {
  const file = path.join(ws.dir, "body.md");
  fs.writeFileSync(file, `\`\`\`mutation-sweep-v1\n${JSON.stringify(entries())}\n\`\`\`\n`);
  const result = runSync(ws, ["--verify-body", file, ...args], 240000);
  const line = result.stderr.match(/^mutation-sweep: seed (\d+), replaying (\S+)$/m);
  return { ...result, seed: line?.[1], ids: line?.[2].split(","), replayed: result.stdout.split("\n").filter(Boolean).map((row) => row.split(":")[0]) };
}

describe("mutation-sweep --verify-body --sample and --seed", () => {
  test("the same seed selects and prints the same ids", (t) => {
    const ws = workspace(t);
    const a = verify(ws, ["--sample", "5", "--seed", "7"]);
    const b = verify(ws, ["--sample", "5", "--seed", "7"]);
    assert.equal(a.status, 0, a.stderr);
    assert.equal(a.seed, "7");
    assert.deepEqual(a.ids, b.ids);
    assert.deepEqual(a.replayed, a.ids);
    assert.equal(a.ids.filter((id) => id.startsWith("k")).length, 5);
  });

  test("a different seed can select different ids", (t) => {
    const ws = workspace(t);
    const picks = new Set([1, 2, 3, 4].map((seed) => verify(ws, ["--sample", "5", "--seed", String(seed)]).ids.join()));
    assert.ok(picks.size > 1);
  });

  test("survived entries are always replayed", (t) => {
    const ws = workspace(t);
    for (const seed of ["1", "2", "3"]) {
      const result = verify(ws, ["--sample", "0", "--seed", seed]);
      assert.deepEqual(result.ids, ["s1", "s2"]);
    }
  });

  test("the default samples 5 and prints a generated seed that repeats the run", (t) => {
    const ws = workspace(t);
    const first = verify(ws, []);
    assert.equal(first.ids.filter((id) => id.startsWith("k")).length, 5);
    assert.deepEqual(verify(ws, ["--seed", first.seed]).ids, first.ids);
  });

  test("--sample all replays every entry", (t) => {
    const ws = workspace(t);
    const result = verify(ws, ["--sample", "all", "--seed", "7"]);
    assert.deepEqual(result.ids, [...KILLED, "s1", "s2"]);
  });

  test("--only restricts the set the sample is drawn from", (t) => {
    const ws = workspace(t);
    const result = verify(ws, ["--only", "k1,k2,k3,s1", "--sample", "2", "--seed", "7"]);
    assert.equal(result.ids.length, 3);
    assert.ok(result.ids.includes("s1"));
    assert.ok(result.ids.every((id) => ["k1", "k2", "k3", "s1"].includes(id)));
  });

  test("rejects a bad --sample, a bad --seed and use without --verify-body", (t) => {
    const ws = workspace(t);
    assert.equal(verify(ws, ["--sample", "-1"]).status, 2);
    assert.equal(verify(ws, ["--sample", "x"]).status, 2);
    assert.equal(verify(ws, ["--seed", "1.5"]).status, 2);
    const list = path.join(ws.dir, "list.json");
    fs.writeFileSync(list, JSON.stringify([{ id: "m1", file: "src.txt", from: "alpha", to: "gamma", command: "true" }]));
    const result = runSync(ws, ["--list", list, "--sample", "3"]);
    assert.equal(result.status, 2);
  });
});
