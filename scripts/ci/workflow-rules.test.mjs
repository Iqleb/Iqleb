import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { globSync, readFileSync } from "node:fs";
import path from "node:path";

const REPO = path.resolve(import.meta.dirname, "../..");
const read = (file) => readFileSync(path.join(REPO, file), "utf8").replaceAll("\r\n", "\n");
const workflow = read(".github/workflows/ci.yml");
const jobs = Object.fromEntries(
  workflow.slice(workflow.indexOf("\njobs:\n")).split(/\n  (?=[a-z-]+:\n)/).slice(1).map((text) => [text.slice(0, text.indexOf(":")), text]),
);
const required = jobs["ci-ok"];
const program = /jq -e '([^']+)'/.exec(required)[1];
const gates = Object.fromEntries([...program.matchAll(/"([a-z-]+)": "([a-z_]+)"/g)].map((match) => [match[1], match[2]]));
const checked = Object.keys(jobs).filter((name) => !["ci-ok", "main-red"].includes(name));

test("the required check waits for every other job", () => {
  const needs = /needs:\s*\[([^\]]*)\]/.exec(required)[1].split(",").map((name) => name.trim()).filter(Boolean);
  assert.deepEqual(needs.sort(), [...checked].sort());
});

test("the required check knows the condition of every job that the plan can skip", () => {
  const conditions = checked.flatMap((name) => {
    const output = /\n    if: needs\.changes\.outputs\.(\w+) == 'true'\n/.exec(jobs[name]);
    return output ? [[name, output[1]]] : [];
  });
  assert.deepEqual(gates, Object.fromEntries(conditions));
});

test("only a skip that the plan asked for passes", { skip: spawnSync("jq", ["--version"]).status !== 0 && "jq is not installed" }, () => {
  const passes = (change) => {
    const needs = Object.fromEntries(checked.map((name) => [name, { result: "success", outputs: {} }]));
    needs.changes.outputs = Object.fromEntries(Object.values(gates).map((output) => [output, "true"]));
    change(needs);
    return spawnSync("jq", ["-e", program], { input: JSON.stringify(needs), encoding: "utf8" }).status === 0;
  };
  assert.ok(passes(() => {}));
  assert.ok(passes((needs) => {
    needs.rust.result = "skipped";
    needs.changes.outputs.rust = "false";
  }));
  for (const name of checked) {
    for (const result of ["skipped", "failure", "cancelled"]) {
      assert.ok(!passes((needs) => (needs[name].result = result)), `${name} ${result}`);
    }
  }
  assert.ok(!passes((needs) => {
    needs.rust.result = "skipped";
    needs.changes.outputs = {};
  }));
});

test("every action from another repository is pinned to a commit", () => {
  for (const file of globSync(".github/{workflows/*.yml,actions/*/action.yml}", { cwd: REPO })) {
    for (const [, action] of read(file).matchAll(/^\s*(?:- )?uses: ([^\s#]+)/gm)) {
      assert.match(action, /^\.\/|@[0-9a-f]{40}$/, file);
    }
  }
});
