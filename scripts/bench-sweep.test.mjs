import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { main, parseSweep } from "./bench-sweep.mjs";

const HEAD = "a".repeat(40);
const folders = [];
after(() => folders.forEach((folder) => rmSync(folder, { recursive: true, force: true })));

const folder = () => {
  const made = mkdtempSync(join(tmpdir(), "bench-sweep-"));
  folders.push(made);
  return made;
};

const STEPS = "node-modules third-party-notices fmt docs-lint conflict-markers test-hygiene alloc-lint module-graph test-registry deny lock-packages network-crates clippy clippy-features api-surface test closure-copies ipc-contract msrv fuzzing-build typecheck frontend node-script-tests gui-smoke independent-readers mockdata pe-imports other-platform".split(" ");
const SKIPPED = new Set(["docs-lint", "closure-copies", "msrv", "independent-readers"]);

const summary = (mockdata) => STEPS.map((name) => {
  if (SKIPPED.has(name)) return `SKIP  ${name}  — reason`;
  const label = name === "test" ? "test (threads: 2)" : name;
  return `${name === "mockdata" ? mockdata : "PASS"}  ${label}  (${name === "gui-smoke" ? "5.0" : "1.0"}s)`;
});

function log({ head = HEAD, rust = ["test a::one ... ok", "test a::two ... ignored, slow"], counts = "1 passed; 0 failed; 1 ignored", gui = ["  ok  boots"], guiTotal = "1/1", mockdata = "PASS" } = {}) {
  return [
    "run   test (threads: 2)",
    "     Running tests\\integration.rs (C:\\t\\debug\\build\\iqleb-core/0859a1321b4088c6\\out\\integration-0859a1321b4088c6.exe)",
    "",
    "running 2 tests",
    ...rust,
    "",
    `test result: ok. ${counts}; 0 measured; 0 filtered out; finished in 1.00s`,
    "pass  test (threads: 2)  (3.0s: build 1.0s, run 2.0s)",
    "=== node lane output ===",
    " Test Files  1 passed (1)",
    "      Tests  2 passed (2)",
    "run   node-script-tests",
    "▶ suite",
    "  ✔ same name (1.5ms)",
    "  ✔ same name (2ms)",
    "✔ suite (4ms)",
    "﹣ posix only (0.1ms) # SKIP",
    "ℹ tests 3",
    "ℹ suites 1",
    "ℹ pass 2",
    "ℹ fail 0",
    "ℹ cancelled 0",
    "ℹ skipped 1",
    "ℹ todo 0",
    "pass  node-script-tests  (4.0s)",
    "run   gui-smoke",
    "pass  gui-smoke  (5.0s)",
    "=== gui-smoke output ===",
    ...gui,
    `${guiTotal} checks passed`,
    "run   mockdata",
    "======================== 1 passed, 1 skipped in 1.00s =========================",
    "pass  mockdata  (1.0s)",
    "",
    "=== preflight summary — paste this into the PR body ===",
    "ROOT  C:\\t",
    `HEAD  ${head}`,
    ...summary(mockdata),
    "",
  ].join("\n");
}

const vitest = (status = "passed") => ({
  testResults: [{ name: "/r/src/a.test.ts", assertionResults: [{ fullName: "a works", status }, { fullName: "a also", status: "passed" }] }],
});

const collected = '<testcase classname="" name="t.test_b"><skipped message="collection skipped" /></testcase>';

const junit = '<testsuite><testcase classname="t.test_a" name="test_x[&quot;q&quot;]" time="1" /><testcase classname="t.test_a" name="test_y"><skipped message="no" /></testcase></testsuite>';

const full = (text = log()) => parseSweep(text, { vitest: vitest(), pytest: junit, root: "/r" });

test("a complete sweep yields every named test and outcome", () => {
  const sweep = full();
  assert.deepEqual([sweep.problems, sweep.missing, sweep.head], [[], [], HEAD]);
  assert.deepEqual([...sweep.inventories.rust], [["iqleb-core tests/integration.rs :: a::one", ["ok"]], ["iqleb-core tests/integration.rs :: a::two", ["ignored"]]]);
  assert.deepEqual(sweep.inventories.node.get("suite > same name"), ["ok", "ok"]);
  assert.deepEqual(sweep.inventories.node.get("posix only"), ["skipped"]);
  assert.deepEqual([...sweep.inventories.gui.keys()], ["boots"]);
  assert.deepEqual([...sweep.inventories.vitest.keys()], ["src/a.test.ts :: a works", "src/a.test.ts :: a also"]);
  assert.deepEqual([...sweep.inventories.pytest], [['t.test_a :: test_x["q"]', ["ok"]], ["t.test_a :: test_y", ["skipped"]]]);
});

test("a log without vitest and pytest names is incomplete, not empty", () => {
  const sweep = parseSweep(log());
  assert.deepEqual(sweep.problems, []);
  assert.equal(sweep.missing.length, 2);
  assert.ok(!("vitest" in sweep.inventories));
});

test("a child process run inside a test does not count twice", () => {
  const rust = ["test a::one ... ignored, child only", "test a::two ... ok", "", "running 1 test", "test a::one ... ok", "", "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.1s"];
  const sweep = full(log({ rust }));
  assert.deepEqual(sweep.problems, []);
  assert.deepEqual([...sweep.inventories.rust.values()], [["ignored"], ["ok"]]);
});

test("repeated, lost and miscounted results are problems", () => {
  const cases = [
    [log({ rust: ["test a::one ... ok", "test a::one ... ok", "test a::two ... ignored"] }), /is reported twice/],
    [log({ rust: ["test a::one ... ok"] }), /other counts/],
    [log({ gui: ["  ok  boots"], guiTotal: "2/2" }), /gui: the named checks differ/],
    [log().replace(/^test result.*$/m, ""), /has no result/],
    [log({ mockdata: "FAIL" }), /step mockdata failed/],
    [log().replace(/^HEAD .*$/m, ""), /no preflight summary/],
  ];
  for (const [text, expected] of cases) assert.match(full(text).problems.join("\n"), expected);
  assert.match(parseSweep(log(), { vitest: { testResults: [] }, pytest: junit }).problems.join(), /vitest: the named report differs/);
  assert.match(parseSweep(log(), { vitest: vitest(), pytest: "<testsuite />" }).problems.join(), /pytest: the named report differs/);
});

const repo = folder();
const git = (...args) => execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], { cwd: repo, encoding: "utf8" }).trim();
git("init", "-q");
git("commit", "-q", "--allow-empty", "-m", "x");
const commit = git("rev-parse", "HEAD");

const digest = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");

mkdirSync(join(repo, "node_modules", "vitest"), { recursive: true });
appendFileSync(join(repo, ".git", "info", "exclude"), "node_modules/\n");
writeFileSync(join(repo, "node_modules", "vitest", "vitest.mjs"), 'import fs from "node:fs";fs.writeFileSync(process.argv.at(-1).slice("--outputFile=".length),fs.readFileSync(process.env.FAKE_VITEST));if(process.env.FAKE_DIRTY)fs.writeFileSync("moved","")');

const fake = join(folder(), "sweep.cjs");
writeFileSync(fake, 'const fs=require("node:fs");fs.writeFileSync(process.env.PYTEST_ADDOPTS.match(/--junit-xml="([^"]+)"$/)[1],fs.readFileSync(process.env.FAKE_JUNIT));process.stdout.write(fs.readFileSync(process.env.FAKE_LOG));process.exitCode=Number(process.env.FAKE_EXIT)');

async function capture(text, { exit = 0, condition = "warm", env = {}, extra = [] } = {}) {
  const inputs = folder();
  const out = join(inputs, "run");
  writeFileSync(join(inputs, "log"), text);
  writeFileSync(join(inputs, "junit"), junit);
  writeFileSync(join(inputs, "vitest"), JSON.stringify(vitest()));
  const faked = { FAKE_LOG: join(inputs, "log"), FAKE_JUNIT: join(inputs, "junit"), FAKE_VITEST: join(inputs, "vitest"), FAKE_EXIT: String(exit) };
  const outer = { ...process.env };
  delete outer.PYTEST_ADDOPTS;
  const printed = [];
  const status = await main(["capture", "--out", out, "--condition", condition, ...extra, "--", process.execPath, fake], { cwd: repo, env: { ...outer, ...env, ...faked }, print: (line) => printed.push(line), echo: () => {} });
  const file = join(out, "evidence.json");
  return { status, out, file, printed, pin: () => `${file}@${digest(file)}` };
}

async function compare(baseline, candidate, ...extra) {
  const printed = [];
  const args = ["compare", ...[baseline].flat().flatMap((pin) => ["--baseline", pin]), "--baseline-commit", commit, ...[candidate].flat().flatMap((pin) => ["--candidate", pin]), "--candidate-commit", commit, ...extra];
  const status = await main(args, { print: (line) => printed.push(line) });
  return { status, output: printed.join("\n") };
}

const recorded = log({ head: commit });
const run = async (text = recorded, options) => (await capture(text, options)).pin();

function altered(made, change) {
  const evidence = JSON.parse(readFileSync(made.file, "utf8"));
  change(evidence);
  writeFileSync(made.file, JSON.stringify(evidence));
  return made.pin();
}

test("capture records pins, timing, host pressure and queue wait", async () => {
  const events = join(folder(), "bench.events");
  writeFileSync(events, `${JSON.stringify({ event: "acquire", waitedSec: 12.5 })}\n`);
  const made = await capture(recorded, { extra: ["--events", events, "--sample-ms", "100"] });
  assert.equal(made.status, 0);
  const evidence = JSON.parse(readFileSync(made.file, "utf8"));
  assert.deepEqual([evidence.commit, evidence.clean, evidence.exit, evidence.waitSec, evidence.condition], [commit, true, 0, 12.5, "warm"]);
  assert.ok(evidence.pressure.samples >= 1 && evidence.pressure.minFreeDiskGiB > 0);
  assert.ok(evidence.files["sweep.log"] && evidence.files["pytest.xml"] && evidence.wallSec >= 0);
});

test("equivalent complete runs compare as equivalent with timings", async () => {
  const result = await compare(await run(), await run(recorded.replace("gui-smoke  (5.0s)\nSKIP", "gui-smoke  (2.0s)\nSKIP").replace("SKIP  docs-lint  — reason", "PASS  docs-lint  (1.0s)")));
  assert.equal(result.status, 0, result.output);
  assert.match(result.output, /INVENTORY rust 2 -> 2/);
  assert.match(result.output, /STEP_S gui-smoke 5 -> 2/);
  assert.match(result.output, /WAIT_S not measured -> not measured/);
  assert.match(result.output, /RESULT EQUIVALENT/);
});

test("a removed or changed test fails and an added one needs a flag", async () => {
  const baseline = await run();
  const smaller = await compare(baseline, await run(log({ head: commit, rust: ["test a::one ... ok", "test a::three ... ignored"] })));
  assert.equal(smaller.status, 1);
  assert.match(smaller.output, /REMOVED rust .*a::two/);
  const changed = await compare(baseline, await run(log({ head: commit, rust: ["test a::one ... ignored", "test a::two ... ok"] })));
  assert.match(changed.output, /CHANGED rust .*a::one: ok -> ignored/);
  const more = await run(log({ head: commit, gui: ["  ok  boots", "  ok  quits"], guiTotal: "2/2" }));
  assert.equal((await compare(baseline, more)).status, 1);
  assert.equal((await compare(baseline, more, "--allow-added")).status, 0);
});

test("missing, duplicate, failed and tampered evidence is rejected", async () => {
  const baseline = await run();
  const reject = async (candidate, expected) => {
    const result = await compare(baseline, candidate);
    assert.equal(result.status, 4, result.output);
    assert.match(result.output, expected);
  };
  await reject(join(folder(), "evidence.json@00"), /unreadable evidence/);
  await reject(baseline, /given twice/);
  await reject((await capture(recorded, { extra: ["--no-vitest-names"] })).pin(), /missing or invalid vitest, files/);
  const failed = await capture(recorded, { exit: 3 });
  assert.equal(failed.status, 4);
  await reject(failed.pin(), /missing or invalid vitest, files/);
  await reject(altered(await capture(recorded), (evidence) => (evidence.exit = 3)), /sweep exited 3/);
  await reject(await run(log({ head: "b".repeat(40) })), /names HEAD/);
  const tampered = await capture(recorded);
  const pin = tampered.pin();
  appendFileSync(join(tampered.out, "sweep.log"), "x");
  await reject(pin, /changed after the capture/);
});

test("runs from another condition or environment are incompatible unless a knob is declared", async () => {
  const baseline = await run();
  const cold = await compare(baseline, await run(recorded, { condition: "cold" }));
  assert.match(cold.output, /incompatible with the first run: condition/);
  const tuned = await run(recorded, { env: { IQLEB_LANES: "4" } });
  assert.match((await compare(baseline, tuned)).output, /incompatible with the first run: environment/);
  assert.equal((await compare(baseline, tuned, "--knob", "IQLEB_LANES")).status, 0);
});

test("a manifest without its metadata or measurements is rejected", async () => {
  const baseline = await run();
  const fields = ["id", "commit", "clean", "root", "condition", "command", "host", "toolchain", "cargoConfig", "env", "startedAt", "exit", "wallSec", "waitSec", "pressure", "vitest", "files"];
  const made = await capture(recorded);
  const original = readFileSync(made.file, "utf8");
  for (const field of fields) {
    writeFileSync(made.file, original);
    const result = await compare(baseline, altered(made, (evidence) => delete evidence[field]));
    assert.equal(result.status, 4, field);
    assert.match(result.output, new RegExp(`missing or invalid ${field}`));
  }
  const changes = [(evidence) => (evidence.env = {}), (evidence) => (evidence.pressure = {}), (evidence) => (evidence.wallSec = "1"), (evidence) => (evidence.toolchain.rustc = null)];
  for (const change of changes) {
    writeFileSync(made.file, original);
    assert.equal((await compare(baseline, altered(made, change))).status, 4);
  }
});

test("shortened, repeated or skipped summaries and wrong declared counts are problems", () => {
  const cases = [
    [log().replace("PASS  test (threads", "FAIL  test\nPASS  test (threads"), /step test is listed twice/],
    [log().replace(/^PASS {2}clippy {2}.*\n/m, ""), /step clippy is missing/],
    [log().replace("PASS  clippy  (", "SKIP  clippy  ("), /step clippy was skipped/],
    [log().replace("PASS  clippy  (", "PASS  extra  (1.0s)\nPASS  clippy  ("), /step extra is not a known/],
    [log().replace(/^(HEAD .*)$/m, "$1\n$1"), /names HEAD twice/],
    [log().replace("ℹ fail 0", "ℹ fail 1"), /node: the named results differ/],
    [log().replace("ℹ pass 2", "ℹ pass 1"), /node: the named results differ/],
    [log().replace("ℹ todo 0", ""), /node: the named results differ/],
    [log().replace("running 2 tests", "running 999999 tests"), /declares 999999 tests and names 2/],
    [log().replace("running 2 tests", ""), /result without its test count/],
    [log().replace("running 2 tests", "").replace(/^test a::.*$/gm, ""), /result without its test count/],
    [log().replace("2 passed (2)", "1 passed | 1 failed (2)"), /vitest: the named report differs/],
  ];
  for (const [text, expected] of cases) assert.match(full(text).problems.join("\n"), expected);
});

test("a child process with a wrong declared count is a problem", () => {
  const rust = ["test a::one ... ignored", "test a::two ... ok", "running 9 tests", "test a::one ... ok", "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.1s"];
  assert.match(full(log({ rust })).problems.join(), /other counts than it declared/);
});

test("--allow-added never waives a lost outcome of a repeated name", async () => {
  const swapped = recorded.replace("﹣ posix only (0.1ms) # SKIP", "✔ posix only (1ms)\n✔ posix only (1ms)").replace("ℹ tests 3", "ℹ tests 4").replace("ℹ pass 2", "ℹ pass 4").replace("ℹ skipped 1", "ℹ skipped 0");
  const result = await compare(await run(), await run(swapped), "--allow-added");
  assert.equal(result.status, 1, result.output);
  assert.match(result.output, /CHANGED node posix only: skipped -> ok,ok/);
});

test("an inherited PYTEST_ADDOPTS is part of the environment", async () => {
  const baseline = await run();
  const tuned = await run(recorded, { env: { PYTEST_ADDOPTS: "-x" } });
  assert.match((await compare(baseline, tuned)).output, /incompatible with the first run: environment/);
  assert.equal((await compare(baseline, tuned, "--knob", "PYTEST_ADDOPTS")).status, 0);
});

test("an inherited junit argument does not take the place of the capture's own", async () => {
  const outside = join(folder(), "outer.xml").replaceAll("\\", "/");
  const made = await capture(recorded, { env: { PYTEST_ADDOPTS: `--junit-xml="${outside}"` } });
  assert.equal(made.status, 0);
  assert.ok(JSON.parse(readFileSync(made.file, "utf8")).files["pytest.xml"]);
  assert.ok(!existsSync(outside));
});

test("a checkout that changes during the vitest run is not clean", async () => {
  const baseline = await run();
  const moved = await run(recorded, { env: { FAKE_DIRTY: "1" } });
  rmSync(join(repo, "moved"));
  assert.match((await compare(baseline, moved, "--knob", "FAKE_DIRTY")).output, /dirty or moved/);
});

test("a second preflight summary cannot replace the first", () => {
  const first = log().slice(log().indexOf("=== preflight summary"));
  const text = `${log().replace("PASS  clippy  (1.0s)", "FAIL  clippy")}\n${first}`;
  assert.match(full(text).problems.join(), /more than one preflight summary/);
});

test("vitest and pytest entries need their identity even when totals match", () => {
  const nameless = vitest();
  delete nameless.testResults[0].assertionResults[0].fullName;
  assert.match(parseSweep(log(), { vitest: nameless, pytest: junit, root: "/r" }).problems.join(), /vitest: a test has no file or name/);
  const unfiled = vitest();
  unfiled.testResults[0].name = "";
  assert.match(parseSweep(log(), { vitest: unfiled, pytest: junit }).problems.join(), /vitest: a test has no file or name/);
  for (const broken of [junit.replace('classname="t.test_a" name="test_x', 'name="test_x'), junit.replace(' name="test_y"', "")]) {
    assert.match(parseSweep(log(), { vitest: vitest(), pytest: broken }).problems.join(), /pytest: a test has no class or name/);
  }
  const skipped = log().replace("1 passed, 1 skipped", "1 passed, 2 skipped");
  assert.deepEqual(parseSweep(skipped, { vitest: vitest(), pytest: junit.replace("</testsuite>", `${collected}</testsuite>`), root: "/r" }).problems, []);
});

test("a test run without its binary header is a problem", () => {
  assert.match(full(log().replace(/^ +Running .*$/m, "")).problems.join(), /no binary header/);
  const later = log().replace("pass  test (threads", "running 1 test\ntest b ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored;\npass  test (threads");
  assert.match(full(later).problems.join(), /no binary header/);
});

test("a passing step needs a duration", () => {
  for (const row of ["PASS  clippy", "PASS  clippy  (1.2.3s)", "PASS  clippy  (-1s)"]) {
    assert.match(full(log().replace("PASS  clippy  (1.0s)", row)).problems.join(), /step clippy has no duration/);
  }
});

test("usage errors exit 2", async () => {
  const quiet = { cwd: repo, print: () => {}, echo: () => {} };
  assert.equal(await main([], quiet), 2);
  assert.equal(await main(["compare", "--baseline", "x@y"], quiet), 2);
  assert.equal(await main(["capture", "--out", join(repo, "in"), "--condition", "warm", "--", "x"], quiet), 2);
});
