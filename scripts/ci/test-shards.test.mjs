import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { HEAVY, shards, testNames } from "./test-shards.mjs";

const REPO = path.resolve(import.meta.dirname, "../..");
const target = (name, more = {}) => ({ name, kind: ["test"], test: true, ...more });
const metadata = (...targets) => ({ packages: [{ targets: HEAVY.flat().map((name) => target(name)) }, { targets }] });
const named = (commands) => commands.flat().filter((_, at, all) => all[at - 1] === "--test");

test("every test target is in exactly one shard, a new one included", () => {
  const names = testNames(metadata(target("brand_new"), target("integration")));
  const all = shards(names).flatMap(named);
  assert.deepEqual([...all].sort(), names);
  assert.ok(named(shards(names)[3]).includes("brand_new"));
});

test("a target cargo test leaves out is not named", () => {
  const names = testNames(metadata(target("needs_fuzzing", { "required-features": ["fuzzing"] }), target("off", { test: false }), target("tool", { kind: ["bin"] }), target("contract", { "required-features": ["ts-export"] })));
  assert.deepEqual(names.filter((name) => !HEAVY.flat().includes(name)), ["contract"]);
});

test("unit, example and documentation tests have a shard", () => {
  const flags = shards(testNames(metadata()))[2].flat();
  for (const flag of ["--lib", "--bins", "--examples", "--doc"]) assert.ok(flags.includes(flag), flag);
});

test("a renamed heavy target is an error, not a silent gap", () => {
  assert.throws(() => shards(["integration"]), /no such test target/);
});

test("the shards build what the preflight's test step builds, and ci.yml runs each of them", () => {
  const steps = readFileSync(path.join(REPO, "xtask/src/preflight/steps.rs"), "utf8");
  const full = [.../FULL_TEST_ARGS: &\[&str\] = &\[([^\]]*)\]/.exec(steps)[1].matchAll(/"([^"]+)"/g)].map((match) => match[1]);
  const all = shards(testNames(metadata()));
  for (const command of all.flat()) assert.deepEqual(command.slice(0, full.length), full);
  const workflow = readFileSync(path.join(REPO, ".github/workflows/ci.yml"), "utf8");
  const parts = [...workflow.matchAll(/"tests-(\d+)"/g)].map((match) => Number(match[1]));
  assert.deepEqual(parts, all.map((_, at) => at + 1));
});
