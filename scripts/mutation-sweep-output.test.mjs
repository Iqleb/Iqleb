import assert from "node:assert/strict";
import { constants } from "node:buffer";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { ORIGINAL, rows, sweep, workspace } from "./mutation-sweep-fixture.mjs";

const CAP = 64 * 1024;
const FILLER = (bytes) =>
  `node -e 'const fs=require("node:fs"),c=Buffer.alloc(1<<20,121);let r=${bytes};while(r>0){const n=Math.min(r,c.length);let o=0;while(o<n){try{const w=fs.writeSync(1,c,o,n-o);if(w<=0)throw new Error("short write");o+=w}catch(e){if(e.code!=="EAGAIN")throw e}}r-=n}'`;
const WHEN_MUTATED = (action) => `if grep -q ALPHA a.txt; then ${action}; fi; grep -q alpha a.txt`;

const mutation = (id, command, to = "ALPHA") => ({ id, file: "a.txt", from: "alpha", to, command });

describe("mutation-sweep output cap", () => {
  test("a mutant that prints more than a string can hold ends with one killed row and restored bytes", async (t) => {
    assert.ok(600000000 > constants.MAX_STRING_LENGTH);
    const ws = workspace(t);
    const result = await sweep(ws, [mutation("M1", WHEN_MUTATED(`${FILLER(600000000)}; exit 1`))]);
    assert.equal(result.code, 0, result.stderr);
    const table = rows(result.stdout);
    assert.equal(table.length, 1);
    assert.match(table[0], /\| killed \| output truncated \|$/);
    assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
    assert.deepEqual(fs.readdirSync(path.join(ws.tmp, "iqleb-mutation-sweep")), []);
  });

  test("output of exactly the cap is kept whole and one byte more is truncated", async (t) => {
    const ws = workspace(t);
    const result = await sweep(ws, [
      mutation("AT", WHEN_MUTATED(`${FILLER(CAP)}; exit 1`)),
      mutation("OVER", WHEN_MUTATED(`${FILLER(CAP + 1)}; exit 1`)),
    ]);
    const table = rows(result.stdout);
    assert.match(table[0], /\| killed \| - \|$/);
    assert.match(table[1], /\| killed \| output truncated \|$/);
  });

  test("failing tests are counted from the kept tail and the dropped head is not counted", async (t) => {
    const ws = workspace(t);
    const print = `echo 'test dropped1 ... FAILED'; echo 'test dropped2 ... FAILED'; ${FILLER(2 * CAP)}; echo; echo 'test kept ... FAILED'; exit 1`;
    const result = await sweep(ws, [mutation("M1", WHEN_MUTATED(print))]);
    assert.match(rows(result.stdout)[0], /\| killed \| 1, output truncated \|$/);
  });

  test("a survivor whose output exceeds the cap is still a survivor", async (t) => {
    const ws = workspace(t);
    const result = await sweep(ws, [mutation("M1", `${FILLER(2 * CAP)}; true`)]);
    assert.match(rows(result.stdout)[0], /\| survived \| output truncated \|$/);
  });
});

describe("mutation-sweep errors", () => {
  test("a mutant whose run cannot be read reports an error row, restores the file, later mutants run and the exit is non-zero", async (t) => {
    const ws = workspace(t);
    const breakRuns = WHEN_MUTATED(`rm -rf "$TMPDIR"/iqleb-mutation-sweep/*/runs`);
    const result = await sweep(ws, [mutation("M1", breakRuns), mutation("M2", "grep -q alpha a.txt")]);
    assert.equal(result.code, 1, result.stderr);
    const table = rows(result.stdout);
    assert.equal(table.length, 2);
    assert.match(table[0], /\| error: .+ \| - \|$/);
    assert.match(table[1], /\| killed \| - \|$/);
    assert.match(result.stdout, /"verdict":"error: [^"]+"/);
    assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
    assert.deepEqual(fs.readdirSync(path.join(ws.tmp, "iqleb-mutation-sweep")), []);
  });

  test("the original bytes come back exactly, also when the file is not valid UTF-8", async (t) => {
    const ws = workspace(t);
    const bytes = Buffer.from([0x61, 0x6c, 0x70, 0x68, 0x61, 0xff, 0xfe, 0x0a]);
    fs.writeFileSync(ws.file, bytes);
    await sweep(ws, [mutation("M1", "grep -q alpha a.txt")]);
    assert.deepEqual(fs.readFileSync(ws.file), bytes);
  });

  test("a baseline that cannot be spawned exits 2 with the reason instead of crashing", async (t) => {
    const ws = workspace(t);
    ws.root = path.join(ws.dir, "missing");
    const result = await sweep(ws, [mutation("M1", "true")]);
    assert.equal(result.code, 2, result.stderr);
    assert.match(result.stderr, /baseline failed \(exit .*ENOENT/);
  });
});
