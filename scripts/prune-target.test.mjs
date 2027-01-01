import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";

import { prune, pruneBuild } from "./prune-target.mjs";

const HOUR = 3600e3;

function target(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "prune-target-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const dir = path.join(root, "target");
  const unit = (name, ageHours) => {
    const folder = path.join(dir, "debug", "build", "crate", name);
    fs.mkdirSync(folder, { recursive: true });
    const file = path.join(folder, "out");
    fs.writeFileSync(file, "x".repeat(2 ** 20));
    const when = new Date(Date.now() - ageHours * HOUR);
    fs.utimesSync(file, when, when);
    fs.utimesSync(folder, when, when);
    return folder;
  };
  return { root, dir, old: unit("a".repeat(16), 5), fresh: unit("b".repeat(16), 0) };
}

test("units unused for longer than --hours are removed and the rest kept", (t) => {
  const { dir, old, fresh } = target(t);
  assert.match(prune(["--hours", "8", "--target", dir]), /removing 0 unit folders unused for 8 h .*; kept 2$/);
  assert.match(prune(["--target", dir]), /^prune: freed 0\.0 GiB by removing 1 unit folders unused for 2 h under .*build; kept 1$/);
  assert.equal(fs.existsSync(old), false);
  assert.equal(fs.existsSync(fresh), true);
});

test("the target is CARGO_TARGET_DIR, else target under the working directory", (t) => {
  const { root, old } = target(t);
  assert.match(prune([], { CARGO_TARGET_DIR: path.join(root, "missing") }, root), /removing 0 unit folders .*missing.*; kept 0$/);
  assert.equal(fs.existsSync(old), true);
  assert.match(prune([], {}, root), /removing 1 unit folders/);
  assert.equal(fs.existsSync(old), false);
});

test("a negative or non-numeric --hours is refused", () => {
  assert.throws(() => prune(["--hours=-1"]), /non-negative number/);
  assert.throws(() => prune(["--hours", "soon"]), /non-negative number/);
});

const usedUnit = (build, crate, hash, { used, written = used, bytes = 10 }) => {
  const dir = path.join(build, crate, hash);
  fs.mkdirSync(path.join(dir, "fingerprint"), { recursive: true });
  fs.mkdirSync(path.join(dir, "out"), { recursive: true });
  fs.writeFileSync(path.join(dir, "fingerprint", "lib-x"), "f");
  fs.writeFileSync(path.join(dir, "out", "libx.rlib"), "x".repeat(bytes - 1));
  const at = (ms) => new Date(Date.now() - ms);
  for (const file of [path.join(dir, "fingerprint", "lib-x"), path.join(dir, "out", "libx.rlib")]) fs.utimesSync(file, at(used), at(written));
  for (const sub of [path.join(dir, "fingerprint"), path.join(dir, "out"), dir]) fs.utimesSync(sub, at(written), at(written));
  return dir;
};
const seedBuild = (build) => ({
  stale: usedUnit(build, "iqleb-core", "00000000000000aa", { used: 48 * HOUR, bytes: 1000 }),
  middle: usedUnit(build, "iqleb-core", "00000000000000bb", { used: 5 * HOUR, bytes: 300 }),
  fresh: usedUnit(build, "iqleb-core", "00000000000000cc", { used: 0, bytes: 70 }),
  reused: usedUnit(build, "serde", "00000000000000dd", { used: 0.5 * HOUR, written: 72 * HOUR, bytes: 50 }),
});

test("a unit folder last read or written before the cut-off is removed, a recent or reused one is kept, and nothing else is touched", (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "prune-target-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const build = path.join(dir, "debug", "build");
  const units = seedBuild(build);
  const other = path.join(build, "iqleb-core", "not-a-unit");
  fs.mkdirSync(other);
  fs.utimesSync(other, new Date(0), new Date(0));
  assert.deepEqual(pruneBuild(build, 24 * HOUR), { freed: 1000, removed: 1, kept: 3 });
  assert.deepEqual([units.stale, units.middle, units.fresh, units.reused, other].map((unitDir) => fs.existsSync(unitDir)), [false, true, true, true, true]);
  assert.deepEqual(pruneBuild(path.join(dir, "missing"), 0), { freed: 0, removed: 0, kept: 0 });
  assert.deepEqual(pruneBuild(build, NaN), { freed: 0, removed: 0, kept: 3 });
});
