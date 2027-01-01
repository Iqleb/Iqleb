import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";
import { mergeOutcomes, partClaimer, runParts, summarize, workerCount } from "./gui-smoke-parallel.mjs";
import { SHOT_STATES } from "./gui-smoke-shots.mjs";

const GB = 1024 ** 3;

const scratch = (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "iqleb-parts-test-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
};

const emptyMatrix = () => {
  const names = ["A11Y-1", "A11Y-2", "A11Y-3", "A11Y-4", "A11Y-5", "A11Y-6", "SIZE-1", "SIZE-2", "SIZE-3", "SIZE-4", "SIZE-5", "SCALE-1", "SCALE-2", "CONTRAST-1", "CONTRAST-2"];
  return {
    seconds: 1,
    measured: Object.fromEntries(names.map((name) => [name, ["idle", "ready-table", "stopped", "failed", "error", "settings", "converting", "done", "returning-list-open", "maximized"]])),
    found: Object.fromEntries(names.map((name) => [name, []])),
  };
};

const green = () => ({
  results: [{ name: "a", ok: true }],
  deadControls: [], unseenTexts: [], fixedThemes: [], shotStates: [...SHOT_STATES],
  cspViolations: [], pageProblems: [], shotProblems: [], missing: [], duplicated: [], timings: [], broken: [], matrix: [emptyMatrix()],
});

const report = (run) => {
  const lines = [];
  const code = summarize(run, {}, (line) => lines.push(line), (line) => lines.push(line));
  return { code, text: lines.join("\n") };
};

test("the browsers are limited by the processors, the free memory and four", () => {
  assert.equal(workerCount({}, 4, 13 * GB), 4);
  assert.equal(workerCount({}, 32, 8 * GB), 4);
  assert.equal(workerCount({}, 32, 64 * GB), 4);
  assert.equal(workerCount({}, 4, 1 * GB), 1);
  assert.equal(workerCount({ GUI_SMOKE_WORKERS: "3" }, 32, 64 * GB), 3);
});

test("each part is taken by one browser, and a quiet part only by the browser that runs alone", (t) => {
  const dir = scratch(t);
  const results = [[], []];
  const [first, second] = results.map((list) => partClaimer(dir, ["shared"], () => ({ results: list })));
  assert.equal(first.claim(), true);
  results[0].push("from part 0");
  assert.equal(second.claim(), false);
  assert.equal(second.claim(), true);
  results[1].push("from part 1");
  assert.equal(first.claim(), false);
  assert.equal(first.claim({ quiet: true }), false);
  assert.equal(second.claim({ quiet: true }), false);
  const last = partClaimer(dir, ["quiet"], () => ({ results: [] }));
  assert.deepEqual([last.claim(), last.claim(), last.claim({ quiet: true })], [false, false, true]);
  assert.deepEqual(first.outcome().results, [[0, "from part 0"]]);
  assert.deepEqual(second.outcome().results, [[1, "from part 1"]]);
});

test("what the browsers found is put back into the order of the parts, and a part nobody ran is named", () => {
  const outcome = (entries, parts) => ({
    total: 3, parts: parts.map((at) => [at, at]), timings: [], matrix: {},
    ...Object.fromEntries(["results", "deadControls", "unseenTexts", "fixedThemes", "shotStates", "cspViolations", "pageProblems", "shotProblems"].map((name) => [name, []])),
    shotStates: entries,
  });
  const merged = mergeOutcomes([outcome([[2, "c"]], [2]), outcome([[0, "a"]], [0])]);
  assert.deepEqual(merged.shotStates, ["a", "c"]);
  assert.deepEqual(merged.missing, [1]);
});

test("a part two browsers claim to have run is named", () => {
  const outcome = { total: 1, parts: [[0, 0]], timings: [[0, 5]], matrix: {}, results: [], deadControls: [], unseenTexts: [], fixedThemes: [], shotStates: [], cspViolations: [], pageProblems: [], shotProblems: [] };
  assert.deepEqual(mergeOutcomes([outcome, outcome]).duplicated, [0]);
});

test("a part is timed until the browser reaches the next one, also one another browser took", (t) => {
  const dir = scratch(t);
  fs.mkdirSync(path.join(dir, "1"));
  let clock = 0;
  const claimer = partClaimer(dir, ["shared"], () => ({ results: [] }), () => clock);
  claimer.claim();
  clock = 10;
  claimer.claim();
  clock = 50;
  claimer.claim();
  clock = 75;
  assert.deepEqual(claimer.outcome().timings, [[0, 10], [2, 25]]);
});

test("part times are printed only when asked for", () => {
  const run = { ...green(), timings: [[3, 1500, 2]] };
  assert.doesNotMatch(report(run).text, /TIME/);
  const lines = [];
  summarize(run, { timings: true }, () => {}, (line) => lines.push(line));
  assert.deepEqual(lines, ["  TIME part 3 1.5 s, browser 2"]);
});

test("a browser that fails, is killed or leaves no result is reported", async (t) => {
  const dir = scratch(t);
  for (const [end, shown] of [["process.exit(3)", "exit 3"], ["process.exit(0)", "exit 0"], ["process.kill(process.pid, 'SIGKILL')", "ended early"]]) {
    const script = path.join(dir, "worker.cjs");
    fs.writeFileSync(script, end);
    const run = await runParts(script, { ...process.env, GUI_SMOKE_WORKERS: "1" });
    assert.equal(run.broken.length, 1, end);
    assert.ok(run.broken[0].includes(shown), run.broken[0]);
  }
});

test("a part abandoned by a dead browser is named missing and the other browsers keep their numbers", async (t) => {
  const dir = scratch(t);
  const script = path.join(dir, "worker.mjs");
  fs.writeFileSync(script, `
import fs from "node:fs";
import path from "node:path";
import { partClaimer } from ${JSON.stringify(pathToFileURL(path.resolve("scripts/gui-smoke-parallel.mjs")).href)};
const { GUI_SMOKE_PARTS: parts, GUI_SMOKE_TAKE: take, GUI_SMOKE_RESULT: result } = process.env;
const lists = ["results", "deadControls", "unseenTexts", "fixedThemes", "shotStates", "cspViolations", "pageProblems", "shotProblems"];
const claimer = partClaimer(parts, take.split(","), () => Object.fromEntries(lists.map((name) => [name, []])));
if (result.endsWith("result-0.json")) {
  claimer.claim();
  process.exit(3);
}
while (!fs.existsSync(path.join(parts, "0"))) await new Promise((done) => setTimeout(done, 10));
claimer.claim();
claimer.claim();
fs.writeFileSync(result, JSON.stringify({ ...claimer.outcome(), matrix: {} }));
`);
  const run = await runParts(script, { ...process.env, GUI_SMOKE_WORKERS: "2" });
  assert.deepEqual(run.missing, [0]);
  assert.equal(run.broken.length, 1);
  assert.deepEqual(run.timings.map(([at, , browser]) => [at, browser]), [[1, 1]]);
});

test("a run with nothing wrong passes", () => {
  const { code, text } = report(green());
  assert.equal(code, 0, text);
  assert.match(text, /\n24\/24 checks passed|(\d+)\/\1 checks passed/);
});

test("a failed check, a part nobody ran and a browser that died each fail the run", () => {
  for (const [broken, shown] of [
    [{ results: [{ name: "cut-text on the screen x", ok: false }] }, "FAIL  cut-text on the screen x"],
    [{ missing: [4] }, "no browser ran part 4"],
    [{ duplicated: [2] }, "more than one browser ran part 2"],
    [{ broken: ["a gui-smoke worker ended early (exit 1)"] }, "ended early"],
    [{ deadControls: ["idle: Open"] }, "idle: Open"],
  ]) {
    const { code, text } = report({ ...green(), ...broken });
    assert.equal(code, 1, shown);
    assert.ok(text.includes(shown), text);
  }
});

test("a matrix failure of one browser still names its screen", () => {
  const second = emptyMatrix();
  second.found["A11Y-5"] = [["560x480 en: the region stage is not the next one F6 visits", ["stage-tags"]]];
  const { code, text } = report({ ...green(), matrix: [emptyMatrix(), second] });
  assert.equal(code, 1);
  assert.match(text, /stage-tags, 560x480 en: the region stage/);
});
